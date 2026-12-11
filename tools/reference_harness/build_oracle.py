"""Build isolated, explicitly stubbed original-bytecode oracle under local/."""
from pathlib import Path
import argparse
import hashlib
import json
import shutil
import sys
import zipfile

TOOLS_ROOT = Path(__file__).resolve().parents[1]
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))
from common.proc_guard import run_bounded

from class_slice import ClassFile, u2


STUBS = {
 'oracle/Events.java': '''package oracle; public class Events { public static java.util.List<String> values=new java.util.ArrayList<>(); public static void add(String x){values.add(x);} }''',
 'zombie/GameTime.java': '''package zombie; public class GameTime { public static GameTime instance=new GameTime(); public static float multiplier=1; public static long serverMillis; public float getMultiplier(){return multiplier;} public static long getServerTimeMills(){return serverMillis;} }''',
 'zombie/core/Core.java': '''package zombie.core; public class Core { public static boolean debug=false; public static Core getInstance(){return new Core();} public boolean isOptionProgressBar(){return false;} }''',
 'zombie/ui/UIManager.java': '''package zombie.ui; public class UIManager { public static boolean trySetProgressBarValue(int i,float f){return true;} }''',
 'zombie/ai/State.java': '''package zombie.ai; public class State {}''',
 'zombie/ai/states/PlayerActionsState.java': '''package zombie.ai.states; public class PlayerActionsState extends zombie.ai.State { public static PlayerActionsState instance(){return new PlayerActionsState();} }''',
 'zombie/iso/IsoObject.java': '''package zombie.iso; public class IsoObject { public String oracleName=""; public void DirtySlice(){oracle.Events.add("dirty_slice:"+oracleName);} public void flagForHotSave(){oracle.Events.add("hot_save:"+oracleName);} }''',
 'zombie/characters/IsoGameCharacter.java': '''package zombie.characters; public class IsoGameCharacter extends zombie.iso.IsoObject { public boolean organized,disorganized; public boolean hasTrait(zombie.scripting.objects.CharacterTrait t){return t==zombie.scripting.objects.CharacterTrait.ORGANIZED?organized:disorganized;} public boolean isCurrentState(zombie.ai.State s){return false;} public zombie.inventory.InventoryItem getPrimaryHandItem(){return null;} public zombie.inventory.InventoryItem getSecondaryHandItem(){return null;} public void setHideWeaponModel(boolean b){} public boolean removeFromHands(zombie.inventory.InventoryItem i){oracle.Events.add("remove_hands:"+i.key);return true;} public BaseCharacterSoundEmitter getEmitter(){return new BaseCharacterSoundEmitter();} }''',
 'zombie/characters/BaseCharacterSoundEmitter.java': '''package zombie.characters; public class BaseCharacterSoundEmitter { public int stopSound(long s){return 0;} }''',
 'zombie/characters/IsoPlayer.java': '''package zombie.characters; public class IsoPlayer extends IsoGameCharacter { public static boolean present,asleep; public static IsoPlayer getInstance(){return present?new IsoPlayer():null;} public static boolean allPlayersAsleep(){return asleep;} public boolean isLocalPlayer(){return false;} public int getIndex(){return 0;} }''',
 'zombie/inventory/ItemContainer.java': '''package zombie.inventory; public class ItemContainer { public String oracleName; public java.util.ArrayList<InventoryItem> items; }''',
 'zombie/inventory/InventoryItem.java': '''package zombie.inventory; public class InventoryItem { public int id; public String key; public ItemContainer container; public InventoryItem(int i,String k){id=i;key=k;} public int getID(){return id;} public ItemContainer getContainer(){return container;} public void OnAddedToContainer(ItemContainer c){oracle.Events.add("added:"+key+":"+c.oracleName);} public void OnBeforeRemoveFromContainer(ItemContainer c){oracle.Events.add("before_remove:"+key+":"+c.oracleName);} }''',
 'oracle/Hooks.java': '''package oracle; public class Hooks { public static boolean factorySuccess=true; public static int replacementIndex; public static java.util.List<zombie.inventory.InventoryItem> replacements=new java.util.ArrayList<>(); public static java.util.List<String> replacementTypes=new java.util.ArrayList<>(); public static zombie.inventory.InventoryItem factory(zombie.inventory.ItemContainer c,String type){Events.add("factory:"+type);if(!factorySuccess)return null;zombie.inventory.InventoryItem i=new zombie.inventory.InventoryItem(10000+replacementIndex,"replacement"+(++replacementIndex));i.container=c;c.items.add(i);replacements.add(i);replacementTypes.add(type);return i;} public static void added(zombie.inventory.InventoryItem i,zombie.inventory.ItemContainer c){Events.add("added:"+i.key+":"+c.oracleName);} public static void before(zombie.inventory.InventoryItem i,zombie.inventory.ItemContainer c){Events.add("before_remove:"+i.key+":"+c.oracleName);} public static void sync(zombie.inventory.InventoryItem i){Events.add("sync_fields:"+i.key);} public static void copy(zombie.inventory.InventoryItem i,zombie.inventory.InventoryItem source){Events.add("copy_condition:"+i.key+":"+source.key);} }''',
 'zombie/scripting/objects/Item.java': '''package zombie.scripting.objects; public class Item { public boolean disappear=true; public boolean isDisappearOnUse(){return disappear;} }''',
 'zombie/core/Color.java': '''package zombie.core; public class Color { public Color(float r,float g,float b){} }''',
 'zombie/inventory/types/HandWeapon.java': '''package zombie.inventory.types; public class HandWeapon extends zombie.inventory.InventoryItem { public HandWeapon(){super(0,"");} }''',
 'zombie/vehicles/VehiclePart.java': '''package zombie.vehicles; public class VehiclePart {}''',
 'zombie/iso/objects/IsoDeadBody.java': '''package zombie.iso.objects; public class IsoDeadBody extends zombie.iso.IsoObject { public void checkClothing(zombie.inventory.InventoryItem i){oracle.Events.add("corpse_clothing:"+i.key);} }''',
 'zombie/iso/objects/IsoMannequin.java': '''package zombie.iso.objects; public class IsoMannequin extends zombie.iso.IsoObject { public void checkClothing(zombie.inventory.InventoryItem i){oracle.Events.add("mannequin_clothing:"+i.key);} }''',
 'zombie/iso/objects/IsoFeedingTrough.java': '''package zombie.iso.objects; public class IsoFeedingTrough extends zombie.iso.IsoObject { public void onFoodAdded(){oracle.Events.add("trough_added:"+oracleName);} public void onRemoveFood(){oracle.Events.add("trough_removed:"+oracleName);} }''',
 'zombie/iso/IsoCell.java': '''package zombie.iso; public class IsoCell { public void addToProcessItems(zombie.inventory.InventoryItem i){oracle.Events.add("process:"+i.key);} }''',
 'zombie/iso/IsoWorld.java': '''package zombie.iso; public class IsoWorld { public static IsoWorld instance=new IsoWorld(); public IsoCell currentCell=new IsoCell(); }''',
 'zombie/debug/DebugType.java': '''package zombie.debug; public class DebugType { public static DebugType General=new DebugType(),Action=new DebugType(); public void error(String s,Object... args){oracle.Events.add("error:cycle");} public void error(Object o){oracle.Events.add("error:duplicate");} public void debugln(String s,Object... a){} public void noise(String s,Object...a){} public void trace(String s,Object...a){} public void printException(Throwable t,String s,LogSeverity l){} }''',
 'zombie/debug/LogSeverity.java': '''package zombie.debug; public enum LogSeverity { Trace,Error }''',
 'zombie/debug/DebugLog.java': '''package zombie.debug; public class DebugLog { public static boolean isLogEnabled(DebugType t,LogSeverity l){return false;} }''',
 'zombie/chat/ChatManager.java': '''package zombie.chat; public class ChatManager { public static ChatManager getInstance(){return new ChatManager();} public void showServerChatMessage(String s){} }''',
 'zombie/scripting/objects/CharacterTrait.java': '''package zombie.scripting.objects; public enum CharacterTrait { ORGANIZED,DISORGANIZED }''',
 'zombie/characters/BodyDamage/BodyPartType.java': '''package zombie.characters.BodyDamage; public enum BodyPartType { Hand_R,Hand_L,ForeArm_R,ForeArm_L,UpperArm_R,UpperArm_L,Head }''',
 'zombie/characters/BodyDamage/Thermoregulator$ThermalNode.java': '''package zombie.characters.BodyDamage; public class Thermoregulator$ThermalNode { public float skinCelcius,skinSurface; public BodyPartType bodyPartType; }''',
 'zombie/core/math/PZMath.java': '''package zombie.core.math; public class PZMath { public static float abs(float f){return Math.abs(f);} }''',
 'zombie/core/Transaction.java': '''package zombie.core; public class Transaction { public enum TransactionState { Request,Accept,Done,Reject } }''',
 'zombie/network/fields/character/ConnectionPlayer.java': '''package zombie.network.fields.character; public class ConnectionPlayer { public void set(zombie.characters.IsoPlayer p){} public zombie.characters.IsoPlayer getPlayer(){return null;} }''',
 'zombie/network/server/AnimEventEmulator.java': '''package zombie.network.server; public class AnimEventEmulator { public static long max=1000; public static AnimEventEmulator getInstance(){return new AnimEventEmulator();} public long getDurationMax(){return max;} public void remove(zombie.core.NetTimedAction a){} }''',
 'zombie/core/Action.java': '''package zombie.core; public class Action {}''',
 'zombie/core/NetTimedAction.java': '''package zombie.core; public class NetTimedAction extends Action {}''',
 'zombie/core/BuildAction.java': '''package zombie.core; public class BuildAction extends Action {}''',
 'zombie/network/GameServer.java': '''package zombie.network; public class GameServer { public static boolean server=true,fastForward; public static zombie.core.raknet.UdpConnection getConnectionFromPlayer(zombie.characters.IsoPlayer p){return null;} public static void sendAddItemToContainer(zombie.inventory.ItemContainer c,zombie.inventory.InventoryItem i){oracle.Events.add("send_add:"+i.key);} public static void sendRemoveItemFromContainer(zombie.inventory.ItemContainer c,zombie.inventory.InventoryItem i){oracle.Events.add("send_remove:"+i.key);} }''',
 'zombie/network/GameClient.java': '''package zombie.network; public class GameClient { public static boolean client=false,fastForward; }''',
 'zombie/network/IConnection.java': '''package zombie.network; public interface IConnection {}''',
 'zombie/core/raknet/UdpConnection.java': '''package zombie.core.raknet; public class UdpConnection implements zombie.network.IConnection { public boolean isFullyConnected(){return false;} public zombie.core.network.ByteBufferWriter startPacket(){return null;} }''',
 'zombie/core/network/ByteBufferWriter.java': '''package zombie.core.network; public class ByteBufferWriter {}''',
 'zombie/network/PacketTypes.java': '''package zombie.network; public class PacketTypes { public enum PacketType { BuildAction,NetTimedAction,GeneralAction; public void doPacket(zombie.core.network.ByteBufferWriter b){} public void send(IConnection c){} } }''',
 'zombie/network/packets/INetworkPacket.java': '''package zombie.network.packets; public interface INetworkPacket { public static void send(zombie.network.PacketTypes.PacketType p,Object...a){oracle.Events.add("net:cancel");} }''',
 'zombie/core/PerformanceSettings.java': '''package zombie.core; public class PerformanceSettings { public static int fps=60; public static int getLockFPS(){return fps;} }''',
 'zombie/network/ServerOptions.java': '''package zombie.network; public class ServerOptions { public static ServerOptions instance=new ServerOptions(); public DoubleServerOption fastForwardMultiplier=new DoubleServerOption(); public static class DoubleServerOption { public double value; public double getValue(){return value;} } }''',
 'zombie/SlowMotionMultiplier.java': '''package zombie; public class SlowMotionMultiplier { public static float value=1; public float getMultiplier(){return value;} }''',
 'zombie/debug/BooleanDebugOption.java': '''package zombie.debug; public class BooleanDebugOption { public boolean value; public boolean getValue(){return value;} }''',
 'zombie/debug/DebugOptions.java': '''package zombie.debug; public class DebugOptions { public static DebugOptions instance=new DebugOptions(); public BooleanDebugOption freezeTimeOfDay=new BooleanDebugOption(); public zombie.SlowMotionMultiplier getSlowMotionMultiplier(){return new zombie.SlowMotionMultiplier();} }''',
 'se/krka/kahlua/vm/KahluaTable.java': '''package se.krka.kahlua.vm; public interface KahluaTable { Object rawget(Object k); void rawset(Object k,Object v); KahluaTable getMetatable(); String getString(String k); }''',
 'se/krka/kahlua/vm/KahluaThread.java': '''package se.krka.kahlua.vm; public class KahluaThread {}''',
 'oracle/LuaTable.java': '''package oracle; public class LuaTable implements se.krka.kahlua.vm.KahluaTable { public java.util.Map<Object,Object> values=new java.util.HashMap<>(); public LuaTable meta; public Object owner,validValue; public double duration,adjusted; public boolean durationSuccess=true,adjustSuccess=true; public Boolean completeValue=true; public Object rawget(Object k){return values.get(k);} public void rawset(Object k,Object v){values.put(k,v);} public se.krka.kahlua.vm.KahluaTable getMetatable(){return meta;} public String getString(String k){return (String)values.get(k);} }''',
 'oracle/LuaHooks.java': '''package oracle; public class LuaHooks { public static boolean done,rejected,looped; public static int duration; public static byte create(){Events.add("net:create");return 1;} public static void remove(){Events.add("net:remove");} public static Object callback(Object fn,Object arg){LuaTable t=(LuaTable)arg;String name=String.valueOf(fn);String event="lua:"+name;if(name.equals("update"))try{event+=":"+String.format("%08x",Float.floatToRawIntBits(t.owner.getClass().getField("currentTime").getFloat(t.owner)));}catch(Exception e){throw new RuntimeException(e);} Events.add(event);return name.equals("isValid")?t.validValue:null;} }''',
 'se/krka/kahlua/converter/KahluaConverterManager.java': '''package se.krka.kahlua.converter; public class KahluaConverterManager { public Object fromLuaToJava(Object o,Class<?> c){if(c==Integer.class)return ((Number)o).intValue();if(c==Float.class)return ((Number)o).floatValue();return o;} }''',
 'se/krka/kahlua/integration/LuaReturn.java': '''package se.krka.kahlua.integration; public class LuaReturn { boolean ok; Object value; public LuaReturn(boolean k,Object v){ok=k;value=v;} public boolean isSuccess(){return ok;} public Object getFirst(){return value;} }''',
 'se/krka/kahlua/integration/LuaCaller.java': '''package se.krka.kahlua.integration; public class LuaCaller { public Object[] pcall(se.krka.kahlua.vm.KahluaThread th,Object fn,Object arg){return new Object[]{Boolean.TRUE,oracle.LuaHooks.callback(fn,arg)};} public void pcallvoid(se.krka.kahlua.vm.KahluaThread th,Object fn,Object arg){oracle.LuaHooks.callback(fn,arg);} public LuaReturn protectedCall(se.krka.kahlua.vm.KahluaThread th,Object fn,Object[] args){oracle.LuaTable t=(oracle.LuaTable)args[0];String name=String.valueOf(fn);if(name.equals("getDuration")){oracle.Events.add("getDuration");return new LuaReturn(t.durationSuccess,t.duration);}oracle.Events.add("adjustMaxTime:"+String.format("%08x",Float.floatToRawIntBits((Float)args[1])));return new LuaReturn(t.adjustSuccess,t.adjusted);} public Boolean protectedCallBoolean(se.krka.kahlua.vm.KahluaThread th,Object fn,Object arg){oracle.Events.add("complete");return ((oracle.LuaTable)arg).completeValue;} }''',
 'zombie/Lua/LuaManager.java': '''package zombie.Lua; public class LuaManager { public static se.krka.kahlua.integration.LuaCaller caller=new se.krka.kahlua.integration.LuaCaller(); public static se.krka.kahlua.vm.KahluaThread thread=new se.krka.kahlua.vm.KahluaThread(); public static se.krka.kahlua.converter.KahluaConverterManager converterManager=new se.krka.kahlua.converter.KahluaConverterManager(); }'''
}


def build(root, jar):
    local = root / 'local/reference_harness'
    sources, classes = local / 'src', local / 'classes'
    sources.mkdir(parents=True, exist_ok=True)
    classes.mkdir(parents=True, exist_ok=True)
    for name, code in STUBS.items():
        path = sources / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(code, encoding='utf-8')
    oracle_source = Path(__file__).parent / 'Oracle.java'
    shutil.copyfile(oracle_source, sources / 'Oracle.java')
    run_bounded(
        ['javac', '-encoding', 'UTF-8', '-d', str(classes)]
        + [str(p) for p in sources.rglob('*.java')],
        timeout_s=120,
        check=True,
    )
    manifest = []
    with zipfile.ZipFile(jar) as archive:
        def load(name):
            return ClassFile(archive.read(name + '.class'))
        def save(cf):
            output = cf.output()
            path = classes / (cf.name()+'.class')
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(output)
            manifest.append(cf.manifest(output))

        c = load('zombie/inventory/ItemContainer')
        c.retain({'floatingPointCorrection', 'getCapacity', 'getEffectiveCapacity',
                  'getType', 'getVehiclePart', 'AddItem', 'Remove', 'getParent',
                  'getCharacter', 'getContainingItem', 'containsID', 'getItemWithID',
                  'chainContainsContainingItem','setDirty','setDrawDirty'},
                 {'capacity','containingItem','parent','type','vehiclePart','items','id','dirty','drawDirty'})
        # Exclude other overloaded AddItem/Remove variants; the object mutation
        # overloads are retained verbatim, including their Code attributes.
        c.methods = [m for m in c.methods if c.utf[m[1]] not in ('AddItem','Remove') or
                     c.utf[m[2]] in ('(Lzombie/inventory/InventoryItem;)Lzombie/inventory/InventoryItem;',
                                    '(Lzombie/inventory/InventoryItem;)V')]
        c.retained = [m for m in c.retained if m['name'] not in ('AddItem','Remove') or
                      m['descriptor'] in ('(Lzombie/inventory/InventoryItem;)Lzombie/inventory/InventoryItem;',
                                         '(Lzombie/inventory/InventoryItem;)V')]
        c.add_field('oracleOccupied','Z')
        c.add_field('oracleName','Ljava/lang/String;')
        ref = c.ref(9,c.name(),'oracleOccupied','Z')
        c.add_method('isOccupiedVehicleSeat','()Z',b'\x2a\xb4'+u2(ref)+b'\xac')
        ref=c.ref(10,'oracle/Hooks','factory','(Lzombie/inventory/ItemContainer;Ljava/lang/String;)Lzombie/inventory/InventoryItem;')
        c.add_method('AddItem','(Ljava/lang/String;)Lzombie/inventory/InventoryItem;',b'\x2a\x2b\xb8'+u2(ref)+b'\xb0',locals_=2)
        c.default_ctor()
        save(c)

        c=load('zombie/inventory/InventoryItem')
        c.interfaces=[]
        c.super=c.class_('java/lang/Object')
        c.synthetic.append({'reason':'InventoryItem entity superclass isolated; retained Use/getter/setter Code does not invoke superclass methods'})
        c.retain({('Use','(ZZZ)V'),'getID','getContainer','getCurrentUses','setCurrentUses',
            'isDisappearOnUse','isKeepOnDeplete','setColorRed','setColorGreen','setColorBlue','setColor',
            'setCustomColor','setModelIndex','isFavorite','setFavorite'},
            {'id','container','uses','scriptItem','replaceOnUse','module','colorRed','colorGreen','colorBlue',
             'col','customColor','modelIndex','favorite'})
        # Reflection/transport access widening affects no retained Code bytes.
        c.fields=[((flags&~6)|1,n,d,a) for flags,n,d,a in c.fields]
        c.add_field('key','Ljava/lang/String;')
        c.default_ctor()
        objinit=c.ref(10,'java/lang/Object','<init>','()V')
        idref=c.ref(9,c.name(),'id','I'); keyref=c.ref(9,c.name(),'key','Ljava/lang/String;')
        c.add_method('<init>','(ILjava/lang/String;)V',b'\x2a\xb7'+u2(objinit)+b'\x2a\x1b\xb5'+u2(idref)+b'\x2a\x2c\xb5'+u2(keyref)+b'\xb1',locals_=3)
        for name,hook in [('OnAddedToContainer','added'),('OnBeforeRemoveFromContainer','before')]:
            ref=c.ref(10,'oracle/Hooks',hook,'(Lzombie/inventory/InventoryItem;Lzombie/inventory/ItemContainer;)V')
            c.add_method(name,'(Lzombie/inventory/ItemContainer;)V',b'\x2a\x2b\xb8'+u2(ref)+b'\xb1',locals_=2)
        ref=c.ref(10,'oracle/Hooks','copy','(Lzombie/inventory/InventoryItem;Lzombie/inventory/InventoryItem;)V')
        c.add_method('copyConditionStatesFrom','(Lzombie/inventory/InventoryItem;)V',b'\x2a\x2b\xb8'+u2(ref)+b'\xb1',locals_=2)
        ref=c.ref(10,'oracle/Hooks','sync','(Lzombie/inventory/InventoryItem;)V')
        c.add_method('syncItemFields','()V',b'\x2a\xb8'+u2(ref)+b'\xb1')
        c.add_method('synchWithVisual','()V',b'\xb1')
        save(c)

        c=load('zombie/core/math/PZMath')
        c.retain({('abs','(F)F'),('sign','(F)I'),('clamp','(FFF)F')},set())
        save(c)
        c=load('zombie/characters/CharacterStat')
        c.retain({'<init>','<clinit>','register','lambda$register$0','getId','getDefaultValue','getMinimumValue','getMaximumValue','clamp','isAtMinimum','isAtMaximum'})
        c.default_ctor()
        save(c)
        c=load('zombie/characters/Stats')
        c.retain({'<init>','get','set','add','remove',('reset','(Lzombie/characters/CharacterStat;)Z'),
                 'isAtMinimum','isAtMaximum','isAboveMinimum'}, {'stats','enduranceRecharging','lastEndurance'})
        save(c)

        c = load('zombie/characters/CharacterTimedActions/BaseAction')
        c.retain({'<init>','update','finished','hasStalled','reset','setJobDelta','forceStop','forceComplete','start','resetJobDelta',
            'stop','perform','complete','setWaitForFinished','setAllowedWhileDraggingCorpses'})
        c.add_method('stopTimedActionAnim','()V',b'\xb1')
        save(c)

        c=load('zombie/characters/CharacterTimedActions/LuaTimedActionNew')
        c.interfaces=[]
        c.retain({'<init>','valid','start','update','stop','perform','complete','getTime','setTime'},
            {'table','useCustomRemoteTimedActionSync','transactionId','started'})
        save(c)

        c = load('zombie/characters/BodyDamage/Thermoregulator')
        c.retain({'getTimedActionTimeModifier','updateBodyMultipliers'},
            {'nodes','primTotal','secTotal','energyMultiplier','fluidsMultiplier','fatigueMultiplier'})
        c.default_ctor()
        save(c)

        c = load('zombie/core/Action')
        c.interfaces = []
        c.retain({'<init>','set','setTimeData'}, {'lastId','id','state','player','duration','startTime','endTime'})
        c.add_field('oracleDuration','F')
        c.add_field('oraclePerformResult','Z')
        c.add_field('oraclePerformed','Z')
        ref=c.ref(9,c.name(),'oracleDuration','F')
        c.add_method('getDuration','()F',b'\x2a\xb4'+u2(ref)+b'\xae',flags=0)
        flag=c.ref(9,c.name(),'oraclePerformed','Z')
        result=c.ref(9,c.name(),'oraclePerformResult','Z')
        c.add_method('perform','()Z',b'\x2a\x04\xb5'+u2(flag)+b'\x2a\xb4'+u2(result)+b'\xac',flags=0)
        c.add_method('getDescription','()Ljava/lang/String;',b'\x01\xb0')
        c.add_method('update','()V',b'\xb1')
        c.add_method('isUsingTimeout','()Z',b'\x04\xac')
        c.add_method('write','(Lzombie/core/network/ByteBufferWriter;)V',b'\xb1',locals_=2)
        save(c)

        c=load('zombie/core/NetTimedAction')
        c.retain({'<init>','getDuration','getAdjustedDuration','perform'},
            {'type','name','action','isUsingTimeout'})
        save(c)

        c=load('zombie/core/ActionManager')
        c.retain({'<init>','getInstance','update','lambda$update$0','lambda$update$1','<clinit>'},{'actions','instance'})
        ref=c.ref(10,'oracle/LuaHooks','create','()B')
        c.add_method('createNetTimedAction','(Lzombie/characters/IsoPlayer;Lse/krka/kahlua/vm/KahluaTable;)B',b'\xb8'+u2(ref)+b'\xac',locals_=3)
        ref=c.ref(10,'oracle/LuaHooks','remove','()V')
        c.add_method('remove','(Lzombie/characters/IsoPlayer;B)V',b'\xb8'+u2(ref)+b'\xb1',locals_=2,flags=9)
        for name,field_,desc in [('isDone','done','Z'),('isRejected','rejected','Z'),('isLooped','looped','Z'),('getDuration','duration','I')]:
            ref=c.ref(9,'oracle/LuaHooks',field_,desc)
            c.add_method(name,'(Lzombie/characters/IsoPlayer;B)'+desc,b'\xb2'+u2(ref)+b'\xac',locals_=2,flags=9)
        save(c)

        c = load('zombie/core/random/RandAbstract')
        c.interfaces = []
        c.retain({'<init>','Next'}, {'id','rand'})
        save(c)

        c = load('zombie/GameWindow')
        c.retain({('WriteString','(Ljava/io/DataOutputStream;Ljava/lang/String;)V'),
                  ('ReadString','(Ljava/io/DataInputStream;)Ljava/lang/String;')},set())
        c.add_field('oracleIngame','Z',flags=9)
        ref=c.ref(9,c.name(),'oracleIngame','Z')
        c.add_method('isIngameState','()Z',b'\xb2'+u2(ref)+b'\xac',flags=9)
        save(c)
        c = load('zombie/GameWindow$StringUTF')
        save(c)

        c=load('zombie/GameTime')
        fragment=c.code('update','(Z)V')[469:514]
        c.retain({'getMultiplier','getTimeDeltaFromMultiplier','getRealworldSecondsSinceLastUpdate',
            'getWorldAgeHours','getDeltaMinutesPerDay','getSlomoMultiplier','getTimeOfDay',
            'setTimeOfDay','getNightsSurvived','getMinutesPerDay'},
            {'multiplier','fpsMultiplier','multiplierBias','perObjectMultiplier','minutesPerDay',
             'timeOfDay','nightsSurvived'})
        c.rename('oracle/ReferenceTime')
        c.default_ctor()
        # Bytecode interval retains all original instructions and relative branch.
        # Synthetic return exposes local7 (increment); one new stackmap documents
        # the relocated original branch target 503 at offset34.
        frame=u2(1)+b'\xff'+u2(34)+u2(8)+b'\x07'+u2(c.this)+b'\x00'*6+b'\x02'+u2(0)
        c.add_method('oracleAdvanceTime','()F',fragment+b'\x17\x07\xae',stack=3,locals_=8,
                     nested=[(c.text('StackMapTable'),frame)])
        c.synthetic.append({'originalFragment':'zombie/GameTime.update(Z)V',
            'bytecodeStart':469,'bytecodeEndExclusive':514,'fragmentSha256':hashlib.sha256(fragment).hexdigest(),
            'reason':'Expose original uninterrupted/freeze arithmetic block; no full update-loop claim'})
        save(c)
    result = {'sourceJarSha256':hashlib.sha256(jar.read_bytes()).hexdigest(),
              'projector':'Original Code attributes and constant pool indexes retained; unrelated members removed.',
              'stubSources':{n:hashlib.sha256(s.encode()).hexdigest() for n,s in STUBS.items()},
              'stubs':list(STUBS), 'classes':manifest,
              'limitations':['Dependency stubs define controlled inputs and record callbacks; full engine behavior is not executed.',
                'Full thermoregulation is not admitted; thermal-node and stat-definition initial state is injected.',
                'JDK numeric/random fixtures use actual bundled JRE Java semantics, not acquired gameplay methods.']}
    (local/'projection-manifest.json').write_text(json.dumps(result,indent=2),encoding='utf-8')
    print(json.dumps({'classes':len(manifest),'originalCodeAttributes':sum(len(x['originalCodeAttributesRetained']) for x in manifest),'local':str(local)}))
    return classes


if __name__ == '__main__':
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--jar',type=Path,default=Path(r'D:\Dev\Bevy\Project.Zomboid.v42.22.2\projectzomboid.jar'))
    ap.add_argument('--root',type=Path,default=Path(__file__).resolve().parents[2])
    args=ap.parse_args()
    build(args.root,args.jar)
