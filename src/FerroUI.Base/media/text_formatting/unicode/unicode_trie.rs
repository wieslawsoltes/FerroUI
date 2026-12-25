// RichTextKit
// Copyright © 2019 Topten Software. All Rights Reserved.
//
// Licensed under the Apache License, Version 2.0 (the "License"); you may
// not use this product except in compliance with the License. You may obtain
// a copy of the License at
//
// https://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS, WITHOUT
// WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied. See the
// License for the specific language governing permissions and limitations
// under the License.
// Ported from: https://github.com/foliojs/unicode-trie
// Copied from: https://github.com/toptensoftware/RichTextKit

use super::unicode_trie_builder_constants::{
    DATA_GRANULARITY, DATA_MASK, INDEX_1_OFFSET, INDEX_2_BLOCK_LENGTH, INDEX_2_BMP_LENGTH, INDEX_2_MASK, INDEX_SHIFT, LSCP_INDEX_2_OFFSET,
    OMITTED_BMP_INDEX_1_LENGTH, SHIFT_1, SHIFT_2,
};

/// A read only view over a serialized two stage code point trie.
///
/// The index and the data are one array, as in the original, of 16 bits here: the index has places in the array, and the data the numbers of
/// `values`, of which a table has a few hundred. The values themselves for each place would take twice the memory (docs/binary-size.md, section 4.44).
#[derive(Clone, Copy, Debug)]
pub(crate) struct UnicodeTrie<'a> {
    entries: &'a [u16],
    values: &'a [u32],
    high_start: i32,
    error_value: u32,
}

impl<'a> UnicodeTrie<'a> {
    /// The trie of `entries`, of which the first `index_length` are the index.
    ///
    /// # Panics
    /// When an entry leads out of its array: [`get`](Self::get) reads what this has checked. A table that is a constant does not compile then.
    pub(crate) const fn new(entries: &'a [u16], index_length: usize, values: &'a [u32], high_start: i32, error_value: u32) -> Self {
        assert!(0 <= high_start && high_start <= 0x110000);
        let index_1 = INDEX_1_OFFSET as usize;
        let index_1_end = index_1 + if high_start > 0x10000 { ((high_start - 0x10001) >> SHIFT_1) as usize + 1 } else { 0 };
        assert!(index_1_end <= index_length && index_length + DATA_GRANULARITY as usize <= entries.len());
        let mut at = 0;
        while at < index_length {
            let entry = entries[at] as usize;
            if at < INDEX_2_BMP_LENGTH as usize || at >= index_1_end {
                let block = entry << INDEX_SHIFT;
                assert!(index_length <= block && block + DATA_MASK as usize + 1 <= entries.len(), "a block outside of the data");
            } else if at >= index_1 {
                let end = entry + INDEX_2_BLOCK_LENGTH as usize;
                assert!(end <= INDEX_2_BMP_LENGTH as usize || (index_1_end <= entry && end <= index_length), "a block outside of the index");
            }
            at += 1;
        }
        while at < entries.len() {
            assert!((entries[at] as usize) < values.len(), "a number without a value");
            at += 1;
        }
        Self { entries, values, high_start, error_value }
    }

    /// Get the value for a code point as stored in the trie.
    #[inline(always)]
    pub(crate) fn get(&self, code_point: u32) -> u32 {
        // Every place read here was checked by `new`, for all code points.
        let block = if code_point < 0x0d800 || (code_point > 0x0dbff && code_point <= 0x0ffff) {
            // Ordinary BMP code point, excluding leading surrogates.
            // BMP uses a single level lookup.  BMP index starts at offset 0 in the Trie2 index.
            code_point >> SHIFT_2
        } else if code_point <= 0xffff {
            // Lead Surrogate Code Point.  A Separate index section is stored for
            // lead surrogate code units and code points.
            //   The main index has the code unit data.
            //   For this function, we need the code point data.
            // Note: this expression could be refactored for slightly improved efficiency, but
            //       surrogate code points will be so rare in practice that it's not worth it.
            LSCP_INDEX_2_OFFSET as u32 + ((code_point - 0xd800) >> SHIFT_2)
        } else if code_point < self.high_start as u32 {
            // Supplemental code point, use two-level lookup.
            let index_1 = (INDEX_1_OFFSET - OMITTED_BMP_INDEX_1_LENGTH) as u32 + (code_point >> SHIFT_1);
            // SAFETY: `index_1_end` of `new` is one after the last place below `high_start`.
            let index_2 = unsafe { self.entry(index_1) };
            index_2 + ((code_point >> SHIFT_2) & INDEX_2_MASK as u32)
        } else if code_point <= 0x10ffff {
            // SAFETY: the data has the last `DATA_GRANULARITY` entries.
            return unsafe { self.value(self.entries.len() as u32 - DATA_GRANULARITY as u32) };
        } else {
            // The code point is outside of the legal range of 0..0x10ffff.
            return self.error_value;
        };
        // SAFETY: the index of the BMP and of the lead surrogates has `INDEX_2_BMP_LENGTH` entries, and each block the index of the
        // supplementary code points leads to is in the index.
        let data = unsafe { self.entry(block) } << INDEX_SHIFT;
        // SAFETY: each block of data the index leads to is in the data.
        unsafe { self.value(data + (code_point & DATA_MASK as u32)) }
    }

    /// # Safety
    /// `at` is less than the number of entries.
    #[inline(always)]
    unsafe fn entry(&self, at: u32) -> u32 {
        debug_assert!((at as usize) < self.entries.len());
        // SAFETY: the caller's.
        u32::from(unsafe { *self.entries.get_unchecked(at as usize) })
    }

    /// # Safety
    /// `at` is a place of the data.
    #[inline(always)]
    unsafe fn value(&self, at: u32) -> u32 {
        // SAFETY: the caller's; `new` checked the numbers in the data.
        unsafe { *self.values.get_unchecked(self.entry(at) as usize) }
    }
}
