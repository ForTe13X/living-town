-- Supply HallWalkStages and HallWalkRun from a private locally measured itinerary.
require "TimedActions/WalkToTimedAction"
require "TimedActions/ISOpenCloseDoor"

local player = getPlayer()
local tick, index = 0, 1
local issued, arrived, previous, actionDoor
local function bit(value) return value and 1 or 0 end
local function doorBetween(a, b)
    local x, y, z = math.max(a[1], b[1]), math.max(a[2], b[2]), a[3]
    local owner = getSquare(x, y, z)
    if not owner then return nil end
    local direction = a[1] == b[1] and GridSquareEdgeFacingDirection.NORTH_SOUTH or GridSquareEdgeFacingDirection.EAST_WEST
    return owner:getDoor(direction)
end
local function collision(a, b)
    return a:testCollideAdjacent(player, b:getX()-a:getX(), b:getY()-a:getY(), 0)
end
local function walk()
    tick = tick + 1
    local at = player:getCurrentSquare()
    if not at then return end
    local x, y, z = at:getX(), at:getY(), at:getZ()
    local room = at:getRoom() and at:getRoom():getName() or "outside"
    local key = x .. "," .. y .. "," .. z
    if key ~= previous then
        print("HALL28 POS", tick, x, y, z, room)
        previous = key
    end
    local stage = HallWalkStages[index]
    if not stage then
        print("HALL28 COMPLETE", index-1, tick)
        Events.OnTick.Remove(walk)
        return
    end
    local p = stage.at
    if x ~= p[1] or y ~= p[2] or z ~= p[3] then
        if not issued then
            local target = getSquare(p[1], p[2], p[3])
            if not target then
                print("HALL28 FAIL unloaded", index, key)
                Events.OnTick.Remove(walk)
                return
            end
            ISTimedActionQueue.add(ISWalkToTimedAction:new(player, target))
            issued = tick
        elseif tick-issued > 1000 then
            print("HALL28 FAIL stalled", index, key)
            Events.OnTick.Remove(walk)
        end
        return
    end
    if not arrived then
        arrived = tick
        print("HALL28 HIT", index, stage.name, tick, x, y, z, room)
        if room ~= stage.room then
            print("HALL28 FAIL room", index, room)
            Events.OnTick.Remove(walk)
            return
        end
        if stage.inspect then
            local other = getSquare(stage.inspect[1],stage.inspect[2],z)
            local door = doorBetween(p, stage.inspect)
            if not door or not instanceof(door,"IsoDoor") then
                print("HALL28 FAIL missing threshold",index)
                Events.OnTick.Remove(walk)
                return
            end
            print("HALL28 THRESHOLD", index, stage.name, bit(door:IsOpen()), bit(door:isLocked()),
                bit(at:isDoorTo(other)), bit(other:isDoorTo(at)), bit(collision(at,other)),
                bit(collision(other,at)), other:getRoom() and other:getRoom():getName() or "outside")
        end
        if stage.open then
            actionDoor = doorBetween(p, stage.open)
            if not actionDoor or not instanceof(actionDoor,"IsoDoor") then
                print("HALL28 FAIL missing common door",index)
                Events.OnTick.Remove(walk)
                return
            end
            print("HALL28 COMMON", index, bit(actionDoor:IsOpen()), bit(actionDoor:isLocked()))
            if actionDoor:isLocked() then
                actionDoor:setLockedByKey(false)
                actionDoor:setLocked(false)
            end
            if not actionDoor:IsOpen() then
                ISTimedActionQueue.add(ISOpenCloseDoor:new(player,actionDoor))
            end
        end
    end
    local dwell = stage.shot and 72 or (stage.open and 70 or 15)
    if tick-arrived < dwell then return end
    if actionDoor and not actionDoor:IsOpen() then
        print("HALL28 FAIL common door still shut", index)
        Events.OnTick.Remove(walk)
        return
    end
    if stage.shot then
        getCore():TakeFullScreenshot(HallWalkRun .. "/" .. stage.shot .. ".png")
    end
    index = index + 1
    issued, arrived, actionDoor = nil, nil, nil
end
Events.OnTick.Add(walk)
