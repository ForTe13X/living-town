import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/** Count visual join relationships through the installed parser and compiled roof queries. */
public final class RoofSeamProbe {
    private record Profile(Object roof, int sprites) {}

    private static Object field(Object owner, String name) throws ReflectiveOperationException {
        Field field = owner.getClass().getDeclaredField(name);
        field.setAccessible(true);
        return field.get(owner);
    }

    public static void main(String[] args) throws ReflectiveOperationException {
        Class<?> managerClass = Class.forName("zombie.seams.SeamManager");
        Object manager = managerClass.getMethod("getInstance").invoke(null);
        Class<?> modClass = Class.forName("zombie.seams.SeamManager$ModData");
        Constructor<?> constructor = modClass.getDeclaredConstructor(String.class, String.class);
        constructor.setAccessible(true);
        Object mod = constructor.newInstance("game", Path.of(args[0]).toAbsolutePath().toString());
        Object data = field(mod, "data");
        data.getClass().getMethod("init").invoke(data);
        ArrayList.class.getMethod("add", Object.class).invoke(field(manager, "modData"), mod);

        Class<?> spriteClass = Class.forName("zombie.iso.sprite.IsoSprite");
        Class<?> roofClass = Class.forName("zombie.core.properties.RoofProperties");
        Method resolve = roofClass.getMethod("initSprite", spriteClass);
        Object sprite = spriteClass.getConstructor().newInstance();
        Map<String, Profile> profiles = new LinkedHashMap<>();
        int sets = 0, records = 0, aliases = 0, missing = 0;
        for (Object tileset : (List<?>) field(field(data, "file"), "tilesets")) {
            sets++;
            String name = (String) field(tileset, "name");
            spriteClass.getField("tilesetName").set(sprite, name);
            for (Object tile : (List<?>) field(tileset, "tiles")) {
                records++;
                int column = (int) field(tile, "col");
                int row = (int) field(tile, "row");
                spriteClass.getField("tileSheetIndex").setInt(sprite, row * 8 + column);
                Object roof = resolve.invoke(null, sprite);
                if (roof == null) {
                    missing++;
                    continue;
                }
                Object resolved = field(roof, "seamFileTile");
                if (resolved != tile) aliases++;
                String key = (String) field(resolved, "tileName");
                Profile old = profiles.get(key);
                profiles.put(key, new Profile(roof, old == null ? 1 : old.sprites + 1));
            }
        }
        if (profiles.isEmpty()) throw new IllegalStateException("No roof profiles in supplied media directory");
        System.out.println("measure,count");
        System.out.println("tilesets," + sets);
        System.out.println("annotated_tiles," + records);
        System.out.println("resolved_via_alias," + aliases);
        System.out.println("unresolved," + missing);
        System.out.println("effective_profiles," + profiles.size());
        for (String join : List.of("SameLevelEast", "SameLevelSouth", "LevelBelowEast", "LevelBelowSouth")) {
            Method matches = roofClass.getMethod("isJoined" + join, roofClass);
            int compatible = 0, oneWay = 0, reflexive = 0;
            long weighted = 0;
            for (Profile a : profiles.values()) {
                for (Profile b : profiles.values()) {
                    if (!(boolean) matches.invoke(a.roof, b.roof)) continue;
                    compatible++;
                    weighted += (long) a.sprites * b.sprites;
                    if (a == b) reflexive++;
                    if (!(boolean) matches.invoke(b.roof, a.roof)) oneWay++;
                }
            }
            System.out.println(join + "_compatible_ordered_profile_pairs," + compatible);
            System.out.println(join + "_same_profile," + reflexive);
            System.out.println(join + "_reverse_order_fails_same_query," + oneWay);
            System.out.println(join + "_compatible_ordered_sprite_pairs," + weighted);
        }
    }
}
