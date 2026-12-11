-- Install a private HotelWalkStages itinerary before running in a fresh game.
-- Capture starts after the current player, map and FMOD mixer have loaded.
require "TimedActions/WalkToTimedAction"
require "TimedActions/ISOpenCloseDoor"

local player = getPlayer()
local tick, index = 0, 1
local issued, arrived, previous, actionDoor
local attempts = 0
local lastStairSample
local function bit(value) return value and 1 or 0 end
local function roomName(square)
    return square:getRoom() and square:getRoom():getName() or "outside"
end
local function doorBetween(a, b)
    local owner = getSquare(math.max(a[1], b[1]), math.max(a[2], b[2]), a[3])
    if not owner then return nil end
    local axis = a[1] == b[1] and GridSquareEdgeFacingDirection.NORTH_SOUTH
        or GridSquareEdgeFacingDirection.EAST_WEST
    return owner:getDoor(axis)
end
local function collision(a, b)
    return bit(a:testCollideAdjacent(player, b:getX()-a:getX(), b:getY()-a:getY(), 0))
end

local visit
local function stop(reason)
    print("HOTEL29 FAIL", index, reason, tick)
    Events.OnTick.Remove(visit)
end
local function inspect(phase, stage, edge, a, b)
    print("HOTEL29 DOOR", phase, index, stage.name, bit(edge:IsOpen()), bit(edge:isLocked()),
        bit(edge:isLockedByKey()), bit(a:isDoorTo(b)), bit(b:isDoorTo(a)),
        collision(a,b), collision(b,a), roomName(a), roomName(b))
end

local function sampleLight(stage, elapsed)
    for _,label in ipairs(stage.lightNames or {"hall","guest","bath"}) do
        local p=stage.light[label]
        local tile=getSquare(p[1],p[2],p[3])
        if not tile then stop("unloaded light target "..label);return end
        print("HALL32 LIGHT",stage.name,elapsed,label,roomName(tile),
            bit(tile:getCanSee(0)),bit(tile:getSeen(0)),tile:getDarkMulti(0),
            tile:getTargetDarkMulti(0),tile:getLightLevel(0),actionDoor and bit(actionDoor:IsOpen()) or -1)
    end
end

visit = function()
    tick = tick + 1
    local square = player:getCurrentSquare()
    if not square then return end
    local x,y,z = square:getX(),square:getY(),square:getZ()
    if HotelWalkSampleStairs and square:HasStairs() then
        local fx,fy = player:getX()-x,player:getY()-y
        local sample = x..","..y..","..z..","..math.floor(fx*4)..","..math.floor(fy*4)
        if sample ~= lastStairSample then
            print("HOTEL30 STAIR",tick,x,y,z,fx,fy,square:getApparentZ(fx,fy),player:getZ())
            lastStairSample = sample
        end
    end
    local key = x..","..y..","..z
    if key ~= previous then
        print("HOTEL29 POS",tick,x,y,z,roomName(square))
        previous = key
    end
    local stage=HotelWalkStages[index]
    if not stage then
        print("HOTEL29 COMPLETE",index-1,tick)
        Events.OnTick.Remove(visit)
        return
    end
    if stage.closedSales then
        for _,boundary in ipairs(stage.closedSales) do
            local door=doorBetween(boundary[1],boundary[2])
            if not door or door:IsOpen() then stop("protected sales door open or missing "..stage.name);return end
        end
        if stage.outdoorGrade and z == 0 and roomName(square) ~= "outside" and roomName(square) ~= "emptyoutside" then
            stop("entered a grade room on the outside stair route "..roomName(square));return
        end
        if not arrived and x==stage.at[1] and y==stage.at[2] and z==stage.at[3] then
            print("SHOP33 GUARD",index,stage.name,#stage.closedSales,bit(stage.outdoorGrade),tick)
        end
    end
    local p=stage.at
    if x~=p[1] or y~=p[2] or z~=p[3] then
        if not issued then
            local target=getSquare(p[1],p[2],p[3])
            if not target then stop("unloaded destination "..stage.name);return end
            ISTimedActionQueue.add(ISWalkToTimedAction:new(player,target))
            attempts=attempts+1
            issued=tick
        elseif tick-issued>550 then
            print("HOTEL29 PATH_RETRY",stage.name,attempts,key,tick)
            if attempts>=2 then stop("stalled "..stage.name);return end
            ISTimedActionQueue.clear(player)
            issued=nil
        end
        return
    end
    if not arrived then
        arrived=tick
        print("HOTEL29 HIT",index,stage.name,tick,x,y,z,roomName(square))
        local room = roomName(square)
        local outdoor = stage.room == "outdoor" and (room == "outside" or room == "emptyoutside")
        if room~=stage.room and not outdoor then stop("unexpected room "..room);return end
        if stage.look then player:faceLocation(stage.look[1],stage.look[2]) end
        if stage.vehicles then
            local seen = {}
            local nearest, best=nil,99999
            for cx=x-24,x+24 do
                for cy=y-24,y+24 do
                    local sq=getSquare(cx,cy,z)
                    local v=sq and sq:getVehicleContainer()
                    if v and not seen[v] then
                        seen[v]=true
                        print("PARKING45 CAR",index,v:getScriptName(),v:getX(),v:getY())
                        local distance=(v:getX()-x)^2+(v:getY()-y)^2
                        if distance<best then nearest,best=v,distance end
                    end
                end
            end
            if nearest then player:faceLocation(nearest:getX(),nearest:getY()) end
            print("PARKING45 SURVEY",index)
        end
        if stage.support then
            print("HOTEL30 SUPPORT",index,x,y,z,bit(square:TreatAsSolidFloor()),roomName(square))
            for _,d in ipairs({{0,-1},{1,0},{0,1},{-1,0}}) do
                local other=getSquare(x+d[1],y+d[2],z)
                if other then
                    print("HOTEL30 SIDE",index,d[1],d[2],bit(other:TreatAsSolidFloor()),collision(square,other),collision(other,square))
                end
            end
        end
        if stage.open then
            local other=getSquare(stage.open[1],stage.open[2],z)
            actionDoor=doorBetween(p,stage.open)
            if not other or not actionDoor or not instanceof(actionDoor,"IsoDoor") then
                stop("ordinary door missing "..stage.name);return
            end
            inspect("before",stage,actionDoor,square,other)
            if stage.verifyOnly and actionDoor:IsOpen() == (stage.close == true) then
                stop("restored door state differs "..stage.name);return
            end
            if actionDoor:isLocked() and not (stage.close and not actionDoor:IsOpen()) then
                print("HOTEL29 RESEARCH_UNLOCK",index,stage.name)
                actionDoor:setLockedByKey(false)
                actionDoor:setLocked(false)
            end
            if actionDoor:IsOpen() == (stage.close == true) then
                ISTimedActionQueue.add(ISOpenCloseDoor:new(player,actionDoor))
            end
        end
    end
    if stage.light and (tick-arrived)%15 == 0 then sampleLight(stage,tick-arrived) end
    if tick-arrived < (stage.settleTicks or (stage.open and 90 or (stage.shot and 75 or 12))) then return end
    if actionDoor then
        local other=getSquare(stage.open[1],stage.open[2],z)
        inspect("after",stage,actionDoor,square,other)
        if actionDoor:IsOpen() == (stage.close == true) then stop("door missed target "..stage.name);return end
    end
    if stage.shot then
        getCore():TakeFullScreenshot(HotelWalkRun.."/"..stage.shot..".png")
        print("HOTEL29 SHOT",stage.shot,tick)
    end
    index=index+1
    issued,arrived,actionDoor=nil,nil,nil
    attempts=0
end
Events.OnTick.Add(visit)
