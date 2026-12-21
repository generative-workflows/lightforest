--[[ Stops future calls. Safe to invoke repeatedly, including from a callback. ]]
export type Cancel = () -> ()

type Native = {
    now: () -> number,
    after: (number, () -> ()) -> Cancel,
    onFrame: ((number) -> ()) -> Cancel,
}

local native: Native = ...
local time = {}

--[[ Returns fractional seconds since app startup on a monotonic clock. ]]
function time.now(): number
    return native.now()
end

--[[ Calls callback once after at least the given number of seconds. ]]
function time.after(seconds: number, callback: () -> ()): Cancel
    return native.after(seconds, callback)
end

--[[
    Calls callback on each available frame until cancelled. The timestamp
    uses the same clock as now. A busy app skips missed frames.
]]
function time.onFrame(callback: (number) -> ()): Cancel
    return native.onFrame(callback)
end

return table.freeze(time)
