-- Observe a real window and its two curtain states without moving the camera.
local player=getPlayer()
local age=0
local curtain=nil
local window=nil
local square=nil
local before=nil
local function sample(stage)
    print("CURTAIN SAMPLE", stage, curtain:IsOpen(), window:IsOpen(),
        square:getX(),square:getY(),square:getZ(),square:getLightLevel(0))
    getCore():TakeFullScreenshot(HotelWalkRun.."/"..stage..".png")
end
local function failed(reason)
    print("HOTEL29 FAIL", reason)
end
local function reachableCurtain(origin)
    for radius = 0, 3 do
        for dx = -radius, radius do
            for dy = -radius, radius do
                local s = getSquare(origin:getX() + dx, origin:getY() + dy, origin:getZ())
                if s then
                    local objects = s:getObjects()
                    for i = 0, objects:size() - 1 do
                        local candidate = objects:get(i)
                        if instanceof(candidate, "IsoCurtain") and candidate:canInteractWith(player) then
                            local attached = candidate:getObjectAttachedTo()
                            if instanceof(attached, "IsoWindow") then
                                return candidate, attached
                            end
                        end
                    end
                end
            end
        end
    end
end
local function inspect()
    age = age + 1
    if age == 1 then
        square = player:getCurrentSquare()
        curtain, window = reachableCurtain(square)
        if not curtain then
            failed("no reachable curtain attached to a window")
            return
        end
        before=curtain:IsOpen()
        player:faceThisObjectAlt(curtain)
    elseif age==45 then sample("01-arrival")
    elseif age==70 or age==200 then
        ISTimedActionQueue.add(ISOpenCloseCurtain:new(player,curtain))
    elseif age==165 then
        if curtain:IsOpen()==before then failed("curtain did not change");return end
        sample("02-toggled")
    elseif age==295 then
        if curtain:IsOpen()~=before then failed("curtain did not return");return end
        sample("03-restored")
    elseif age==315 then
        Events.OnTick.Remove(inspect)
        print("HOTEL29 COMPLETE")
    end
end
Events.OnTick.Add(inspect)
