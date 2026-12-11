-- Scripted native-engine research walkthrough. Uses ordinary game action APIs.
-- Tutorial safety settings remain enabled; this is reference evidence, not a Rust game port.
local run='__RUN_NAME__'
Events.OnTick.Remove(Tutorial1.Tick)
TutorialFocus.unset()
if TutorialMessage.instance then TutorialMessage.instance:removeFromUIManager() end
local player=getPlayer()
player:setIgnoreInputsForDirection(false)
player:setIgnoreAimingInput(false)
player:setIgnoreContextKey(false)
setGameSpeed(1)

local started=getTimestampMs()
local frame=0
local nextFrame=0
local nextTrace=0
local finished=false
local stage=-1
local bottle=nil
local apple=nil
local crate=nil
local zombie=nil
local doorClosed=false
local chapters={
    {0,'A controlled beginning','Original engine / tutorial safety / scripted inputs'},
    {30,'Approaching the kitchen','Native pathfinding and movement'},
    {65,'One item, one owner','Real timed inventory transfers'},
    {100,'Thirst has a cost','Drinking through the original Lua action'},
    {135,'A short meal','Consumption, progress and interruption'},
    {175,'Opening the route','A door changes the traversable world'},
    {215,'Outside the shelter','Camera, cutaways and world streaming'},
    {260,'A controlled threat','Native zombie perception / training safety enabled'},
    {310,'Retreat and recovery','Separate movement, action and body state'},
    {365,'Inspect the consequence','Inventory and survival state remain observable'},
    {410,'Preserve this world','Original save writer / compatibility work follows'},
    {450,'The research checkpoint','Measured method parity / broader fidelity remains open'}
}

local Overlay=ISPanel:derive('ReferenceCaptureOverlay')
function Overlay:render()
    self:drawRect(0,0,self.width,self.height,0.87,0.025,0.04,0.045)
    self:drawRect(0,0,4,self.height,1,0.45,0.85,0.64)
    local elapsed=(getTimestampMs()-started)/1000
    local c=chapters[math.max(1,stage+1)]
    self:drawText('SURVIVAL / LAB   -   ORIGINAL GAME REFERENCE',20,12,0.52,0.88,0.68,1,UIFont.Small)
    self:drawText(c[2],20,34,0.93,0.96,0.95,1,UIFont.Medium)
    self:drawText(c[3],20,65,0.65,0.74,0.76,1,UIFont.Small)
    self:drawText(string.format('%02d:%02d / 08:00     Programmatic game input; no desktop automation',math.floor(elapsed/60),math.floor(elapsed%60)),20,86,0.65,0.74,0.76,1,UIFont.Small)
end
local overlay=Overlay:new(30,28,780,116)
overlay:initialise();overlay:addToUIManager();overlay:setAlwaysOnTop(true)

local function walk(x,y)
    local square=getSquare(x,y,0)
    if square then ISTimedActionQueue.add(ISWalkToTimedAction:new(player,square)) end
end
local function getCounter()
    local square=getSquare(156,155,0)
    if not square then return nil end
    for i=0,square:getObjects():size()-1 do local o=square:getObjects():get(i) if o:getContainer() then return o:getContainer() end end
end
local function inventoryVisible(visible)
    local page=getPlayerInventory(0)
    if not page then print('REFERENCE_CAPTURE inventory_missing');return end
    page:setVisible(visible)
    if visible and page.setPinned then page:setPinned() end
    print('REFERENCE_CAPTURE inventory_visible',visible,page.Type or 'unknown',page.isCollapsed)
end
local function door(x,y)
    local square=getSquare(x,y,0)
    if not square then return nil end
    for i=0,square:getObjects():size()-1 do local o=square:getObjects():get(i) if instanceof(o,'IsoDoor') then return o end end
end
local function chapter(index)
    if index==1 then
        walk(155,156)
    elseif index==2 then
        crate=getCounter()
        if crate then
            bottle=crate:AddItem('Base.WaterBottle')
            apple=crate:AddItem('Base.Apple')
            if bottle and bottle:getFluidContainer() then
                bottle:getFluidContainer():addFluid(Fluid.Water,1.0)
                print('REFERENCE_CAPTURE fixture_water',bottle:getFluidContainer():getAmount())
            end
            crate:setExplored(true)
            ISTimedActionQueue.add(ISInventoryTransferAction:new(player,bottle,crate,player:getInventory()))
            ISTimedActionQueue.add(ISInventoryTransferAction:new(player,apple,crate,player:getInventory()))
        end
        inventoryVisible(true)
    elseif index==3 then
        player:getStats():set(CharacterStat.THIRST,0.7)
        if bottle then ISTimedActionQueue.add(ISDrinkFromBottle:new(player,bottle,3)) end
    elseif index==4 then
        if apple then ISTimedActionQueue.add(ISEatFoodAction:new(player,apple,1)) end
    elseif index==5 then
        inventoryVisible(false)
        walk(151,160)
        local d=door(150,162)
        if d then d:setLocked(false);if not d:IsOpen() then d:ToggleDoor(player) end end
    elseif index==6 then
        walk(150,164)
        walk(154,165)
    elseif index==7 then
        local list=addZombiesInOutfit(160,165,0,1,'TutorialDad',0)
        if list and list:size()>0 then zombie=list:get(0);zombie:setTarget(player) end
        getCore():setCollideZombies(true)
        walk(153,166)
    elseif index==8 then
        walk(150,164);walk(151,160)
    elseif index==9 then
        inventoryVisible(true)
        print('REFERENCE_CAPTURE inspect',player:getStats():get(CharacterStat.THIRST),player:getBodyDamage():getHealth())
    elseif index==10 then
        save(false)
    elseif index==11 then
        inventoryVisible(false)
        walk(153,158)
    end
end

local function update()
    if finished then return end
    local now=getTimestampMs()
    local elapsed=(now-started)/1000
    for i=1,#chapters do
        if elapsed>=chapters[i][1] and stage<i-1 then
            stage=i-1
            print('REFERENCE_CAPTURE chapter',stage,chapters[i][2],player:getX(),player:getY())
            local ok,err=pcall(chapter,stage)
            if not ok then print('REFERENCE_CAPTURE action_error',stage,tostring(err)) end
            getCore():TakeFullScreenshot(string.format('%s/chapter-%02d.png',run,stage))
        end
    end
    if elapsed>=340 and not doorClosed then
        doorClosed=true
        local d=door(150,162)
        if d and d:IsOpen() then d:ToggleDoor(player);print('REFERENCE_CAPTURE retreat_door_closed') end
    end
    if elapsed>=nextTrace then
        print('REFERENCE_TRACE',elapsed,player:getX(),player:getY(),player:getZ(),getGameTime():getMultiplier(),player:getStats():get(CharacterStat.THIRST),player:getInventory():getItems():size())
        nextTrace=nextTrace+1
    end
    if elapsed>=nextFrame then
        getCore():TakeFullScreenshot(string.format('%s/frame-%06d.png',run,frame))
        frame=frame+1;nextFrame=nextFrame+30
    end
    if elapsed>=480 then
        finished=true
        print('REFERENCE_CAPTURE finished',frame,now-started)
        getCore():TakeFullScreenshot(run..'/finished.png')
        Events.OnTick.Remove(update)
    end
end
Events.OnTick.Add(update)
print('REFERENCE_CAPTURE started',started,run)
