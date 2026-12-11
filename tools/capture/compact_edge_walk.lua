-- Run in a fresh private Build 42.22.2 sandbox at (12243,2911). This samples
-- the same local edge in both directions before and after real door actions.
require "TimedActions/WalkToTimedAction"
require "TimedActions/ISOpenCloseDoor"
local p = getPlayer()
local street = {12242,2908,0,false}
local bedroom = {12234,2910,1,true}
local route = {
    {12242,2908,0,"street-before",street,true},
    {12241,2908,0,"street-inside",street,false},
    {12232,2908,0,"yard-kitchen"},
    {12238,2907,0,"stair-foot"},
    {12234,2907,1,"stair-landing"},
    {12234,2909,1,"bed-before",bedroom,true},
    {12234,2910,1,"bed-inside",bedroom,false},
    {12234,2910,1,"bed-return",bedroom,true},
    {12234,2907,1,"landing-return"},
    {12238,2907,0,"stair-return"},
    {12241,2908,0,"street-return",street,true},
    {12242,2908,0,"outside-again",street,false},
    {12243,2911,0,"complete-street"}
}
local shots = {["street-before"]="01-street-door", ["yard-kitchen"]="02-yard-kitchen",
    ["stair-landing"]="03-small-upper", ["bed-before"]="04-bedroom-door",
    ["bed-inside"]="05-bedroom", ["complete-street"]="06-frontage"}

local function bit(value)
    return value and "1" or "0"
end
local function observe(label, phase, tag, a, b)
    if not a or not b then print("EDGE26 MISSING", label, phase, tag); return end
    local function probe(s, t)
        local ok, collision = pcall(function()
            return s:testCollideAdjacent(p,t:getX()-s:getX(),t:getY()-s:getY(),0)
        end)
        return bit(s:isWallTo(t))..bit(s:isWindowTo(t))..bit(s:isDoorTo(t))..
            bit(s:isDoorBlockedTo(t))..bit(s:isBlockedTo(t))..(ok and bit(collision) or "?")
    end
    print("EDGE26 EDGE",label,phase,tag, a:getX(),a:getY(),a:getZ(),b:getX(),b:getY(),
        probe(a,b),probe(b,a),bit(a:TreatAsSolidFloor()),bit(b:TreatAsSolidFloor()))
end
local handles={}
for _,g in ipairs({street,bedroom}) do
    local sq=getSquare(g[1],g[2],g[3])
    handles[g]=sq:getDoor(g[4] and GridSquareEdgeFacingDirection.NORTH_SOUTH or GridSquareEdgeFacingDirection.EAST_WEST)
end
local function sample(a, phase)
    local tag,g=a[4],a[5]
    local z=a[3]
    observe(tag,phase,"party",getSquare(12238,2912,z),getSquare(12238,2913,z))
    if g then
        local x,y=g[1],g[2]
        local own=getSquare(x,y,z)
        for _,d in ipairs({{-1,0,"west"},{1,0,"east"},{0,-1,"north"},{0,1,"south"}}) do
            observe(tag,phase,d[3],own,getSquare(x+d[1],y+d[2],z))
        end
        print("EDGE26 DOOR",tag,phase,bit(handles[g]:IsOpen()))
    end
end
local index,tick,issued,arrived=1,0,nil,nil
local last=""
local function run()
    tick=tick+1
    local s=p:getCurrentSquare()
    if not s then return end
    local a=route[index]
    if not a then
        print("EDGE26 COMPLETE",index-1)
        Events.OnTick.Remove(run)
        return
    end
    local key=s:getX()..","..s:getY()..","..s:getZ()
    if key~=last then
        print("EDGE26 POS",tick,s:getX(),s:getY(),s:getZ(),s:getRoom() and s:getRoom():getName() or "outside")
        last=key
    end
    if s:getX()==a[1] and s:getY()==a[2] and s:getZ()==a[3] then
        if not arrived then
            arrived=tick
            print("EDGE26 HIT",index,a[4],tick)
            sample(a,"before")
            if a[5] then
                local d=handles[a[5]]
                if d:isLocked() then
                    print("EDGE26 RESEARCH-UNLOCK",a[4])
                    d:setLockedByKey(false)
                    d:setLocked(false)
                end
                if d:IsOpen()~=a[6] then ISTimedActionQueue.add(ISOpenCloseDoor:new(p,d)) end
            end
        end
        if tick-arrived<75 then return end
        if a[5] and handles[a[5]]:IsOpen()~=a[6] then
            print("EDGE26 FAIL",a[4],"door action")
            Events.OnTick.Remove(run)
            return
        end
        sample(a,"after")
        if shots[a[4]] then
            getCore():TakeFullScreenshot("compact-edge-v26/"..shots[a[4]]..".png")
        end
        index=index+1
        issued=nil
        arrived=nil
    elseif not issued then
        ISTimedActionQueue.add(ISWalkToTimedAction:new(p,getSquare(a[1],a[2],a[3])))
        issued=tick
    elseif tick-issued>1000 then
        print("EDGE26 FAIL",a[4],"walk",key)
        Events.OnTick.Remove(run)
    end
end
Events.OnTick.Add(run)
