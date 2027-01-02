//! Compound files ([MS-CFB]): folders and files inside one file. Encrypted packages are in them,
//! and so are embedded objects of other programs (`oleObject1.bin`) and the older Office formats.

use crate::{EncryptionError, Result};

const SIGNATURE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
/// The last sector of a chain, and sectors that are not in one.
const END: u32 = 0xFFFF_FFFE;
const FREE: u32 = 0xFFFF_FFFF;
const IN_TABLE: u32 = 0xFFFF_FFFD;
const IN_TABLE_LIST: u32 = 0xFFFF_FFFC;
/// Smaller streams share sectors of 64 bytes.
const SMALL: usize = 4096;
const SMALL_SECTOR: usize = 64;
/// How many sectors of the table the header lists itself.
const IN_HEADER: usize = 109;
const ENTRY: usize = 128;

fn damaged<T>() -> Result<T> {
    Err(EncryptionError::Damaged("its streams cannot be found"))
}

fn number(bytes: &[u8], at: usize) -> u32 {
    let bytes = bytes.get(at..at + 4).and_then(|bytes| bytes.first_chunk());
    bytes.map_or(0, |bytes| u32::from_le_bytes(*bytes))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntryKind {
    Storage,
    Stream,
    Root,
}

#[derive(Debug)]
struct DirectoryEntry {
    kind: EntryKind,
    /// The names of its folders and its own, with slashes between them.
    path: String,
    start: u32,
    size: u64,
}

/// A compound file that is read.
#[derive(Debug)]
pub struct CompoundFile<'a> {
    bytes: &'a [u8],
    sector: usize,
    /// The sector after each one.
    table: Vec<u32>,
    small_table: Vec<u32>,
    /// What the small sectors are in.
    small: Vec<u8>,
    entries: Vec<DirectoryEntry>,
}

impl<'a> CompoundFile<'a> {
    /// Whether a file begins as a compound file.
    pub fn is_compound(bytes: &[u8]) -> bool {
        bytes.starts_with(&SIGNATURE)
    }

    pub fn open(bytes: &'a [u8]) -> Result<Self> {
        if !Self::is_compound(bytes) {
            return Err(EncryptionError::NotEncrypted);
        }
        let shift = bytes.get(30).copied().unwrap_or_default();
        if !matches!(shift, 9 | 12) || bytes.get(32) != Some(&6) {
            return damaged();
        }
        let mut this = Self { bytes, sector: 1 << shift, table: vec![], small_table: vec![], small: vec![], entries: vec![] };
        this.read_table()?;
        this.small_table = this.numbers(&this.chain(&this.table, number(bytes, 60))?)?;
        let sectors = this.chain(&this.table, number(bytes, 48))?;
        let mut directory = Vec::with_capacity(sectors.len() * this.sector);
        for sector in sectors {
            directory.extend_from_slice(this.sector_at(sector)?);
        }
        this.read_directory(&directory)?;
        if let Some(root) = this.entries.iter().find(|entry| entry.kind == EntryKind::Root) {
            let (start, size) = (root.start, root.size);
            if size > 0 {
                this.small = this.large_stream(start, size)?;
            }
        }
        Ok(this)
    }

    fn sector_at(&self, sector: u32) -> Result<&'a [u8]> {
        let start = (sector as usize).checked_add(1).and_then(|sector| sector.checked_mul(self.sector));
        let Some(rest) = start.and_then(|start| self.bytes.get(start..)) else {
            return damaged();
        };
        // Some programs leave out the end of the last sector.
        Ok(&rest[..rest.len().min(self.sector)])
    }

    /// The numbers in some sectors.
    fn numbers(&self, sectors: &[u32]) -> Result<Vec<u32>> {
        let mut numbers = Vec::with_capacity(sectors.len() * self.sector / 4);
        for sector in sectors {
            let sector = self.sector_at(*sector)?;
            numbers.extend((0..self.sector / 4).map(|index| number(sector, index * 4)));
        }
        Ok(numbers)
    }

    fn read_table(&mut self) -> Result<()> {
        let mut sectors: Vec<u32> = (0..IN_HEADER).map(|index| number(self.bytes, 76 + index * 4)).collect();
        let mut more = number(self.bytes, 68);
        let most = self.bytes.len() / self.sector;
        for _ in 0..most {
            if more >= IN_TABLE_LIST {
                break;
            }
            let mut list = self.numbers(&[more])?;
            more = list.pop().unwrap_or(END);
            sectors.extend(list);
        }
        sectors.retain(|sector| *sector < IN_TABLE_LIST);
        sectors.truncate(most);
        self.table = self.numbers(&sectors)?;
        Ok(())
    }

    /// The sectors of a chain.
    fn chain(&self, table: &[u32], start: u32) -> Result<Vec<u32>> {
        let (mut chain, mut sector) = (Vec::new(), start);
        while sector < IN_TABLE_LIST {
            let Some(next) = table.get(sector as usize) else {
                return damaged();
            };
            // A chain that comes back to itself has no end.
            if chain.len() >= table.len() {
                return damaged();
            }
            chain.push(sector);
            sector = *next;
        }
        Ok(chain)
    }

    fn read_directory(&mut self, directory: &[u8]) -> Result<()> {
        let count = directory.len() / ENTRY;
        let entry = |index: u32| -> Option<&[u8]> {
            let start = (index as usize).checked_mul(ENTRY)?;
            directory.get(start..start + ENTRY)
        };
        // The entries of a folder are a tree; an entry has one on both sides and, as a folder, below.
        let mut waiting = vec![(0, String::new())];
        let mut is_seen = vec![false; count];
        while let Some((index, folder)) = waiting.pop() {
            let Some(bytes) = entry(index).filter(|_| !std::mem::replace(&mut is_seen[index as usize], true)) else {
                continue;
            };
            let kind = match bytes[66] {
                1 => EntryKind::Storage,
                2 => EntryKind::Stream,
                5 => EntryKind::Root,
                _ => continue,
            };
            let length = usize::from(u16::from_le_bytes([bytes[64], bytes[65]])).clamp(2, 64) / 2 - 1;
            let units: Vec<u16> = (0..length).map(|index| u16::from_le_bytes([bytes[2 * index], bytes[2 * index + 1]])).collect();
            let name = String::from_utf16_lossy(&units);
            let path = if kind == EntryKind::Root { String::new() } else { format!("{folder}{name}") };
            let inner = if path.is_empty() { String::new() } else { format!("{path}/") };
            waiting.extend([(number(bytes, 68), folder.clone()), (number(bytes, 72), folder)]);
            waiting.push((number(bytes, 76), inner));
            let mut size = u64::from(number(bytes, 120)) | u64::from(number(bytes, 124)) << 32;
            if self.sector == 512 {
                // The upper half can be anything in files with small sectors.
                size &= 0xFFFF_FFFF;
            }
            self.entries.push(DirectoryEntry { kind, path, start: number(bytes, 116), size });
        }
        self.entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(())
    }

    fn large_stream(&self, start: u32, size: u64) -> Result<Vec<u8>> {
        if size > self.bytes.len() as u64 {
            return damaged();
        }
        let size = size as usize;
        let mut data = Vec::with_capacity(size);
        for sector in self.chain(&self.table, start)? {
            data.extend_from_slice(self.sector_at(sector)?);
            if data.len() >= size {
                break;
            }
        }
        if data.len() < size {
            return damaged();
        }
        data.truncate(size);
        Ok(data)
    }

    /// The paths of the streams and their sizes. The names of folders end with a slash.
    pub fn streams(&self) -> impl Iterator<Item = (&str, u64)> {
        let streams = self.entries.iter().filter(|entry| entry.kind == EntryKind::Stream);
        streams.map(|entry| (entry.path.as_str(), entry.size))
    }

    fn find(&self, path: &str) -> Option<&DirectoryEntry> {
        let mut streams = self.entries.iter().filter(|entry| entry.kind == EntryKind::Stream);
        streams.find(|entry| entry.path.eq_ignore_ascii_case(path))
    }

    pub fn has(&self, path: &str) -> bool {
        self.find(path).is_some()
    }

    /// The content of a stream.
    pub fn stream(&self, path: &str) -> Result<Vec<u8>> {
        let Some(entry) = self.find(path) else {
            return Err(EncryptionError::Damaged("one of its streams is missing"));
        };
        if entry.size >= SMALL as u64 {
            return self.large_stream(entry.start, entry.size);
        }
        let size = entry.size as usize;
        let mut data = Vec::with_capacity(size + SMALL_SECTOR);
        for sector in self.chain(&self.small_table, entry.start)? {
            let start = sector as usize * SMALL_SECTOR;
            let rest = self.small.get(start..).unwrap_or_default();
            data.extend_from_slice(&rest[..rest.len().min(SMALL_SECTOR)]);
        }
        if data.len() < size {
            return damaged();
        }
        data.truncate(size);
        Ok(data)
    }
}

/// An entry of the directory that is written.
#[derive(Default)]
struct Node {
    name: String,
    /// Its entries, for a folder.
    children: Vec<usize>,
    data: Option<Vec<u8>>,
    left: Option<usize>,
    right: Option<usize>,
    child: Option<usize>,
    is_red: bool,
    start: Option<u32>,
}

/// A compound file that is made of streams.
pub struct CompoundWriter {
    /// The first one is the root.
    nodes: Vec<Node>,
}

impl Default for CompoundWriter {
    fn default() -> Self {
        Self::new()
    }
}

/// The sectors after the header, and the table of which one follows which.
struct Sectors {
    data: Vec<u8>,
    table: Vec<u32>,
}

const SECTOR: usize = 512;

impl Sectors {
    /// The next number of a sector.
    fn next(&self) -> u32 {
        self.table.len() as u32
    }

    /// Puts bytes into new sectors, and gives the number of the first one.
    fn add(&mut self, bytes: &[u8]) -> u32 {
        let (start, count) = (self.next(), bytes.len().div_ceil(SECTOR));
        if count == 0 {
            return END;
        }
        self.data.extend_from_slice(bytes);
        self.data.resize(self.data.len().next_multiple_of(SECTOR), 0);
        self.table.extend(start + 1..start + count as u32);
        self.table.push(END);
        start
    }
}

impl CompoundWriter {
    pub fn new() -> Self {
        Self { nodes: vec![Node { name: "Root Entry".into(), ..Node::default() }] }
    }

    /// Adds a stream. The names in its path have slashes between them, and up to 31 letters each.
    pub fn add(&mut self, path: &str, data: Vec<u8>) {
        let mut folder = 0;
        for name in path.split('/') {
            let children = &self.nodes[folder].children;
            let known = children.iter().find(|child| self.nodes[**child].name == name).copied();
            folder = known.unwrap_or_else(|| {
                let index = self.nodes.len();
                self.nodes.push(Node { name: name.chars().take(31).collect(), ..Node::default() });
                self.nodes[folder].children.push(index);
                index
            });
        }
        self.nodes[folder].data = Some(data);
    }

    /// Makes a tree of sorted entries: the one in the middle is above the others. Only the lowest
    /// ones are red, so the same number of black ones is above each end.
    fn plant(&mut self, entries: &[usize], depth: u32, lowest: u32) -> Option<usize> {
        let middle = entries.len() / 2;
        let top = *entries.get(middle)?;
        let left = self.plant(&entries[..middle], depth + 1, lowest);
        let right = self.plant(&entries[middle + 1..], depth + 1, lowest);
        let node = &mut self.nodes[top];
        (node.left, node.right) = (left, right);
        node.is_red = depth == lowest && depth > 0;
        Some(top)
    }

    /// The file.
    pub fn finish(mut self) -> Result<Vec<u8>> {
        for index in 0..self.nodes.len() {
            let mut children = std::mem::take(&mut self.nodes[index].children);
            // Shorter names are first, and the others in the order of their capital letters.
            children.sort_by_cached_key(|child| {
                let name = &self.nodes[*child].name;
                (name.encode_utf16().count(), name.to_uppercase())
            });
            let lowest = children.len().checked_ilog2().unwrap_or(0);
            self.nodes[index].child = self.plant(&children, 0, lowest);
        }
        let mut sectors = Sectors { data: vec![0; SECTOR], table: Vec::new() };
        let (mut small, mut small_table) = (Vec::new(), Vec::new());
        for node in &mut self.nodes {
            let Some(data) = &node.data else { continue };
            if data.len() > i32::MAX as usize {
                return Err(EncryptionError::TooLarge);
            }
            node.start = Some(if data.is_empty() {
                END
            } else if data.len() >= SMALL {
                sectors.add(data)
            } else {
                let (start, count) = (small_table.len() as u32, data.len().div_ceil(SMALL_SECTOR) as u32);
                small_table.extend(start + 1..start + count);
                small_table.push(END);
                small.extend_from_slice(data);
                small.resize(small.len().next_multiple_of(SMALL_SECTOR), 0);
                start
            });
        }
        let small_size = small.len();
        self.nodes[0].start = Some(sectors.add(&small));
        small_table.resize(small_table.len().next_multiple_of(SECTOR / 4), FREE);
        let small_table_sectors = small_table.len() / (SECTOR / 4);
        let small_table: Vec<u8> = small_table.iter().flat_map(|number| number.to_le_bytes()).collect();
        let small_table = sectors.add(&small_table);
        let directory = sectors.add(&self.directory(small_size));

        // The table has places for its own sectors, and for those of the list of them.
        let (used, each) = (sectors.table.len(), SECTOR / 4);
        let (mut count, mut lists) = (0_usize, 0_usize);
        loop {
            let needed = (used + count + lists).div_ceil(each);
            let needed_lists = needed.saturating_sub(IN_HEADER).div_ceil(each - 1);
            if (needed, needed_lists) == (count, lists) {
                break;
            }
            (count, lists) = (needed, needed_lists);
        }
        let first = used as u32;
        sectors.table.resize(used + count, IN_TABLE);
        sectors.table.resize(used + count + lists, IN_TABLE_LIST);
        sectors.table.resize(count * each, FREE);
        sectors.data.extend(sectors.table.iter().flat_map(|number| number.to_le_bytes()));
        let places: Vec<u32> = (first..first + count as u32).collect();
        let first_list = first + count as u32;
        let (in_header, others) = places.split_at(count.min(IN_HEADER));
        for (index, list) in others.chunks(each - 1).enumerate() {
            let mut list = list.to_vec();
            list.resize(each - 1, FREE);
            let is_last = index + 1 == lists;
            list.push(if is_last { END } else { first_list + index as u32 + 1 });
            sectors.data.extend(list.iter().flat_map(|number| number.to_le_bytes()));
        }

        let mut header = SIGNATURE.to_vec();
        header.resize(24, 0);
        // Version 3.62, little-endian, sectors of 512 and of 64 bytes.
        for number in [0x3E_u16, 3, 0xFFFE, 9, 6, 0, 0, 0] {
            header.extend(number.to_le_bytes());
        }
        let small_start = if small_table_sectors == 0 { END } else { small_table };
        let list_start = if lists == 0 { END } else { first_list };
        for number in
            [0, count as u32, directory, 0, SMALL as u32, small_start, small_table_sectors as u32, list_start, lists as u32]
        {
            header.extend(number.to_le_bytes());
        }
        header.extend(in_header.iter().flat_map(|number| number.to_le_bytes()));
        header.resize(SECTOR, 0xFF);
        sectors.data[..SECTOR].copy_from_slice(&header);
        Ok(sectors.data)
    }

    fn directory(&self, small_size: usize) -> Vec<u8> {
        let mut directory = Vec::new();
        let place = |node: Option<usize>| node.map_or(FREE, |node| node as u32).to_le_bytes();
        for (index, node) in self.nodes.iter().enumerate() {
            let start = directory.len();
            let units: Vec<u16> = node.name.encode_utf16().take(31).collect();
            directory.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
            directory.resize(start + 64, 0);
            directory.extend((2 * units.len() as u16 + 2).to_le_bytes());
            let kind = match (index, &node.data) {
                (0, _) => 5,
                (_, None) => 1,
                (_, Some(_)) => 2,
            };
            directory.extend([kind, u8::from(!node.is_red)]);
            directory.extend([place(node.left), place(node.right), place(node.child)].concat());
            // No class, no state and no times.
            directory.resize(start + 116, 0);
            let size = if index == 0 { small_size } else { node.data.as_ref().map_or(0, Vec::len) };
            directory.extend(node.start.unwrap_or(0).to_le_bytes());
            directory.extend((size as u64).to_le_bytes());
        }
        // Places that are not in use.
        while directory.len() % SECTOR != 0 {
            directory.resize(directory.len() + 68, 0);
            directory.extend([0xFF; 12]);
            directory.resize(directory.len() + 48, 0);
        }
        directory
    }
}
