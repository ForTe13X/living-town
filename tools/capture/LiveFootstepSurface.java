import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.util.ArrayList;
import java.util.List;

/** Observe the unmodified sound parameters and the ordered surface inputs under the local walker. */
final class LiveFootstepSurface {
    private final Class<?> character = Class.forName("zombie.characters.IsoGameCharacter");
    private final Class<?> square = Class.forName("zombie.iso.IsoGridSquare");
    private final Class<?> object = Class.forName("zombie.iso.IsoObject");
    private final Class<?> droppedItem = Class.forName("zombie.iso.objects.IsoWorldInventoryObject");
    private final Class<?> sprite = Class.forName("zombie.iso.sprite.IsoSprite");
    private final Class<?> property = Class.forName("zombie.core.properties.IsoPropertyType");
    private final Class<?> props = Class.forName("zombie.core.properties.PropertyContainer");
    private final Object materialProperty = property.getField("FOOTSTEP_MATERIAL").get(null);
    private final Method objects = square.getMethod("getObjects");
    private final Method properties = object.getMethod("getProperties");
    private final Method isStair = object.getMethod("isStairsObject");
    private final Method getSprite = object.getMethod("getSprite");
    private final Method has = props.getMethod("has", property);
    private final Method get = props.getMethod("get", property);
    private final Method snow = Class.forName("zombie.iso.IsoCell").getMethod("gridSquareIsSnow", int.class, int.class, int.class);
    private final Method glass = square.getMethod("getBrokenGlass");
    private final Method water = square.getMethod("getPuddlesInGround");
    private final Class<?> players = Class.forName("zombie.characters.IsoPlayer");
    private final Class<?> trait = Class.forName("zombie.scripting.objects.CharacterTrait");
    private final Object deaf = trait.getField("DEAF").get(null);
    private final Method hasTrait = players.getMethod("hasTrait", trait);
    private final Method getZ = character.getMethod("getZ");
    private final Method floor = Class.forName("zombie.core.math.PZMath").getMethod("fastfloor", float.class);
    private final Class<?> manager = Class.forName("fmod.fmod.FMODManager");
    private final Method countListeners = manager.getMethod("getNumListeners");
    private Object previousActor, base, overlay;
    private final Method baseKind, overlayKind;

    LiveFootstepSurface() throws ReflectiveOperationException {
        baseKind = Class.forName("zombie.audio.parameters.ParameterFootstepMaterial").getDeclaredMethod("getMaterial");
        overlayKind = Class.forName("zombie.audio.parameters.ParameterFootstepMaterial2").getDeclaredMethod("getMaterial");
        baseKind.setAccessible(true);
        overlayKind.setAccessible(true);
    }

    private static String quote(String value) {
        return value == null ? "null" : "\"" + value.replace("\\", "\\\\").replace("\"", "\\\"") + "\"";
    }

    private String listenerFields(Object actor) throws ReflectiveOperationException {
        int listeners = (int)countListeners.invoke(manager.getField("instance").get(null));
        Object[] slots = (Object[])players.getField("players").get(null);
        int count = players.getField("numPlayers").getInt(null);
        float height = (float)getZ.invoke(actor);
        List<String> entries = new ArrayList<>();
        Boolean below = null;
        for (int i = 0; i < count; i++) {
            Object other = slots[i];
            if (other == null) { entries.add("null"); continue; }
            boolean isDeaf = (boolean)hasTrait.invoke(other, deaf);
            float z = (float)getZ.invoke(other);
            entries.add(String.format("{\"is_self\":%b,\"deaf\":%b,\"z\":\"%08x\"}",
                other == actor, isDeaf, Float.floatToRawIntBits(z)));
            if (below == null && listeners == 1 && other != actor && !isDeaf) {
                below = (int)floor.invoke(null, z) < (int)floor.invoke(null, height);
            }
        }
        return String.format("\"listener_below\":%b,\"listener_count\":%d,\"actor_z\":\"%08x\",\"players\":[%s]",
            Boolean.TRUE.equals(below), listeners, Float.floatToRawIntBits(height), String.join(",", entries));
    }

    void write(Path out, Object actor, Object tile, Object cell, int x, int y, int z, int seq) throws Exception {
        if (previousActor != actor) {
            base = baseKind.getDeclaringClass().getConstructor(character).newInstance(actor);
            overlay = overlayKind.getDeclaringClass().getConstructor(character).newInstance(actor);
            previousActor = actor;
        }
        List<String> tagged = new ArrayList<>(), sets = new ArrayList<>();
        boolean stairs = false;
        for (Object item : (List<?>)objects.invoke(tile)) {
            Object art = getSprite.invoke(item);
            if (art != null) {
                String group = (String)sprite.getField("tilesetName").get(art);
                if (group != null) sets.add(quote(group));
            }
            if (droppedItem.isInstance(item)) continue;
            Object p = properties.invoke(item);
            if (p == null) continue;
            stairs |= (boolean)isStair.invoke(item);
            if ((boolean)has.invoke(p, materialProperty)) tagged.add(quote((String)get.invoke(p, materialProperty)));
        }
        String first = ((Enum<?>)baseKind.invoke(base)).name(), second = ((Enum<?>)overlayKind.invoke(overlay)).name();
        float puddles = (float)water.invoke(tile);
        String json = String.format("{\"family\":\"footstep_surface\",\"case\":\"walk-%04d\",\"at\":[%d,%d,%d],"
            + "\"input\":{%s,\"snow\":%b,\"stairs\":%b,\"materials\":[%s],\"broken_glass\":%b,"
            + "\"tilesets\":[%s],\"puddles\":\"%08x\"},\"expected\":{\"base\":%s,\"overlay\":%s}}%n",
            seq, x,y,z,listenerFields(actor),snow.invoke(cell,x,y,z),stairs,String.join(",",tagged),glass.invoke(tile)!=null,
            String.join(",",sets),Float.floatToRawIntBits(puddles),quote(first),quote(second));
        Files.writeString(out,json,StandardOpenOption.CREATE,StandardOpenOption.APPEND);
    }
}
