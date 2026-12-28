-- Microbenchmarks of FerroUI C ABI bindings overhead from LuaJIT 2.1 (Issue #2558, Epic #2549).
local ffi = require("ffi")
local script_dir = debug.getinfo(1, "S").source:sub(2):match("(.*/)") or "./"
package.path = script_dir .. "../../../../bindings/lua/full/?.lua;" .. package.path
local ferroui = require("ferroui")

ffi.cdef[[
  typedef struct { long tv_sec; long tv_nsec; } cp_timespec;
  int clock_gettime(int clk_id, cp_timespec *tp);
]]
local CLOCK_MONOTONIC = ffi.os == "OSX" and 6 or 1
local _ts = ffi.new("cp_timespec[1]")
local function now_ns()
  ffi.C.clock_gettime(CLOCK_MONOTONIC, _ts)
  return tonumber(_ts[0].tv_sec) * 1e9 + tonumber(_ts[0].tv_nsec)
end

local SAMPLES = 9
local sink = 0.0

local function measure(fn, iters)
  for i = 0, iters - 1 do fn(i) end
  local res = {}
  for s = 1, SAMPLES do
    local t0 = now_ns()
    for i = 0, iters - 1 do fn(i) end
    res[s] = (now_ns() - t0) / iters
  end
  table.sort(res)
  return res[math.floor(SAMPLES / 2) + 1]
end

local function run(name, fn, iters)
  local ns = measure(fn, iters)
  io.write(string.format("%-48s %9.1f ns/op\n", name, ns))
end

local lib = ferroui.load()
assert(lib.ferro_init() == 0, "ferro_init failed")

local tb = ferroui.TextBlock.new()
tb:set_text("Hello, World!")
local blocks = {}
for i = 1, 100 do blocks[i] = ferroui.TextBlock.new() end
local texts = { [0] = "Hello, World!", [1] = "Clicked 1 time" }

io.write(string.format("call_overhead (LuaJIT): the median of %d samples\n", SAMPLES))
run("write FontSize (double)", function(i)
  tb:set_font_size((i % 2 == 1) and 13.0 or 12.0)
end, 200000)
run("read FontSize with a fallback", function(_)
  sink = tb:get_font_size()
end, 200000)
run("write Text (ASCII)", function(i)
  tb:set_text(texts[i % 2])
end, 200000)
run("100 setter calls", function(i)
  local v = (i % 2 == 1) and 13.0 or 12.0
  for n = 1, 100 do blocks[n]:set_font_size(v) end
end, 5000)

-- Extended benchmarks (enabled once FrameEncoder and SignalTable are present)
if ferroui.FrameEncoder and ferroui.SignalTable then
  local text_prop = ferroui.property_id("Text")
  local font_size_prop = ferroui.property_id("FontSize")
  local root = ferroui.Border.new()
  local labels = {}
  for n = 0, 99 do labels[n] = "Item " .. tostring(n) end
  local enc = ferroui.FrameEncoder.new(8192)
  local sp_id = ferroui.TYPE_IDS["StackPanel"]
  local tb_id = ferroui.TYPE_IDS["TextBlock"]

  run('property_id("FontSize")', function(_)
    sink = tonumber(ferroui.property_id("FontSize"))
  end, 200000)
  run("FrameEncoder: 100 text blocks (encode only)", function(i)
    enc:reset()
    enc:open(sp_id, 0)
    local t0 = texts[i % 2]
    for n = 0, 99 do
      enc:open(tb_id, n + 1)
      enc:str(text_prop, n == 0 and t0 or labels[n])
      enc:close()
    end
    enc:close()
    sink = enc:len()
  end, 20000)
  run("frame: 100 text blocks, one changes (bytes)", function(i)
    enc:reset()
    enc:open(sp_id, 0)
    local t0 = texts[i % 2]
    for n = 0, 99 do
      enc:open(tb_id, n + 1)
      enc:str(text_prop, n == 0 and t0 or labels[n])
      enc:close()
    end
    enc:close()
    enc:commit(root)
  end, 5000)
  ferroui.FrameEncoder.clear(root)

  local tbl = ferroui.SignalTable.new(1024)
  local size_sig = tbl:create_f64(12.0)
  size_sig:bind(tb, font_size_prop)
  tbl:apply()
  local sigs = {}
  for n = 1, 100 do
    local s = tbl:create_f64(12.0)
    s:bind(blocks[n], font_size_prop)
    sigs[n] = s
  end
  tbl:apply()

  run("signal: a store and an apply (FontSize)", function(i)
    size_sig:set_f64((i % 2 == 1) and 13.0 or 12.0)
    tbl:apply()
  end, 200000)
  run("signal: 100 stores and one apply", function(i)
    local v = (i % 2 == 1) and 13.0 or 12.0
    for n = 1, 100 do sigs[n]:set_f64(v) end
    tbl:apply()
  end, 5000)
  run("signal: a load of a watched value", function(_)
    sink = size_sig:get_f64()
  end, 500000)
  root:release()
end

for i = 1, 100 do blocks[i]:release() end
tb:release()
if sink ~= sink then io.write("NaN\n") end
