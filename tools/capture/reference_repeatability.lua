-- Native original-vs-original diagnostic. Controlled scalar states only;
-- ambience, animation/mixer phase, render/UI time and OS overlay remain inputs.
ReferenceRepeatability={run='__RUN_NAME__',zombie=nil,door=nil}
local R=ReferenceRepeatability
Events.OnTick.Remove(Tutorial1.Tick)
TutorialFocus.unset()
if TutorialMessage.instance then TutorialMessage.instance:removeFromUIManager() end
local p=getPlayer()
p:setGodMod(true)
p:setInvincible(true)
ISTimedActionQueue.clear(p)
setGameSpeed(0)
local page=getPlayerInventory(0)
if page then page:setVisible(false) end
local function findDoor()
 local square=getSquare(150,162,0)
 if square then for i=0,square:getObjects():size()-1 do
  local object=square:getObjects():get(i)
  if instanceof(object,'IsoDoor') then return object end
 end end
end
function R.scene(name)
 local inventory=getPlayerInventory(0)
 if inventory then inventory:setVisible(name=='inventory');if name=='inventory' and inventory.setPinned then inventory:setPinned() end end
 if name=='door_zombie' then
  R.door=findDoor()
  if R.door and not R.door:IsOpen() then R.door:setLocked(false);R.door:ToggleDoor(p) end
  if not R.zombie then
   local zombies=addZombiesInOutfit(157,160,0,1,'TutorialDad',0)
   if zombies and zombies:size()>0 then R.zombie=zombies:get(0);R.zombie:setUseless(true);R.zombie:setTarget(nil) end
  end
 end
 print('REFERENCE_REPEAT scene',name,getTimestampMs(),p:isDead(),p:getBodyDamage():getHealth())
end
function R.capture(name,trial)
 local zombieX=R.zombie and R.zombie:getX() or -1
 local zombieY=R.zombie and R.zombie:getY() or -1
 local doorOpen=R.door and R.door:IsOpen() or false
 local inventory=getPlayerInventory(0)
 local visible=inventory and inventory:isVisible() or false
 local data=string.format('{"scene":"%s","trial":%d,"wallClockMillis":%.0f,"x":%.9g,"y":%.9g,"z":%.9g,"timeOfDay":%.9g,"worldAge":%.17g,"multiplier":%.9g,"health":%.9g,"thirst":%.9g,"items":%d,"queue":%d,"cameraX":%.9g,"cameraY":%.9g,"inventoryVisible":%s,"doorOpen":%s,"zombieX":%.9g,"zombieY":%.9g,"dead":%s}',
  name,trial,getTimestampMs(),p:getX(),p:getY(),p:getZ(),getGameTime():getTimeOfDay(),getGameTime():getWorldAgeHours(),getGameTime():getMultiplier(),p:getBodyDamage():getHealth(),p:getStats():get(CharacterStat.THIRST),p:getInventory():getItems():size(),p:getCharacterActions():size(),IsoCamera.getOffX(0),IsoCamera.getOffY(0),tostring(visible),tostring(doorOpen),zombieX,zombieY,tostring(p:isDead()))
 print('REFERENCE_REPEAT state',data)
 getCore():TakeFullScreenshot(string.format('%s/%s-%d.png',R.run,name,trial))
end
function R.sound(name,trial)
 local handle=getSoundManager():playUISound('UISelectListItem')
 print('REFERENCE_REPEAT sound',name,trial,getTimestampMs(),'UISelectListItem',handle)
end
print('REFERENCE_REPEAT ready',getTimestampMs())
