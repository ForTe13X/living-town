-- Set AttachedHomeStudyBounds = {minX, minY, maxX, maxY} in the loaded world.
-- Bounds are inclusive. Capture after the streamed building's squares settle.
local bounds = AttachedHomeStudyBounds
assert(bounds and #bounds == 4, "Set AttachedHomeStudyBounds in the native study cache")
local function bit(value)
    return value and "1" or "0"
end
local function edge(square, other, north)
    if not other then return "-" end
    local axis = north and GridSquareEdgeFacingDirection.NORTH_SOUTH or GridSquareEdgeFacingDirection.EAST_WEST
    local door = square:getDoor(axis)
    return bit(square:isWallTo(other)) .. bit(square:isWindowTo(other))
        .. bit(square:isBlockedTo(other)) .. bit(door and instanceof(door, "IsoDoor"))
        .. bit(square:isHoppableTo(other))
end
for z = 0, 1 do
    for y = bounds[2], bounds[4] do
        for x = bounds[1], bounds[3] do
            local square = getSquare(x, y, z)
            if square then
                local room = square:getRoom()
                print("ROW25 TILE", x, y, z, room and room:getName() or "outside",
                    bit(square:TreatAsSolidFloor()), bit(square:isFree(false)), bit(square:HasStairs()),
                    edge(square, getSquare(x-1, y, z), false), edge(square, getSquare(x, y-1, z), true))
            end
        end
    end
end
