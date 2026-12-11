import java.lang.reflect.Array;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Objects;

/** Exercise both shipped footstep selectors on real tile objects, a synthetic weather cell and local players. */
public final class FootstepSurfaceProbe {
    private static final String NULL_ALIAS = "<tagged null>";
    private static final Class<?> CELL = type("zombie.iso.IsoCell");
    private static final Class<?> SQUARE = type("zombie.iso.IsoGridSquare");
    private static final Class<?> PERSON = type("zombie.characters.IsoPlayer");
    private static final Class<?> ACTOR = type("zombie.characters.IsoGameCharacter");
    private static final Class<?> PROP = type("zombie.core.properties.IsoPropertyType");
    private static final Class<?> SPRITE = type("zombie.iso.sprite.IsoSprite");
    private static final Class<?> OBJECT = type("zombie.iso.IsoObject");
    private static final Class<?> ITEM = type("zombie.iso.objects.IsoWorldInventoryObject");
    private static final Class<?> TRAIT = type("zombie.scripting.objects.CharacterTrait");
    private final Object cell = CELL.getConstructor(int.class, int.class).newInstance(64, 64);
    private final Object material = PROP.getField("FOOTSTEP_MATERIAL").get(null);
    private final Object actor = allocate(PERSON);
    private final Object[] listeners = (Object[])PERSON.getField("players").get(null);
    private final Object fmod = type("fmod.fmod.FMODManager").getField("instance").get(null);
    private final Object base = parameter("ParameterFootstepMaterial"), overlay = parameter("ParameterFootstepMaterial2");
    private final Method baseValue = selector(base), overlayValue = selector(overlay);
    private final Object square, snowGrid, glass = allocate(type("zombie.iso.objects.IsoBrokenGlass"));
    private final int x, y;

    private static Class<?> type(String name) {
        try { return Class.forName(name, false, FootstepSurfaceProbe.class.getClassLoader()); }
        catch (ClassNotFoundException failure) { throw new IllegalStateException(name, failure); }
    }

    private static Field field(Class<?> owner, String name) throws ReflectiveOperationException {
        Field result = owner.getDeclaredField(name);
        result.setAccessible(true);
        return result;
    }

    // Actors and the texture identity need no vehicle, animation system or graphics device.
    private static Object allocate(Class<?> kind) throws ReflectiveOperationException {
        Class<?> allocator = type("sun.misc.Unsafe");
        return allocator.getMethod("allocateInstance", Class.class)
                .invoke(field(allocator, "theUnsafe").get(null), kind);
    }

    private Object parameter(String name) throws ReflectiveOperationException {
        return type("zombie.audio.parameters." + name).getConstructor(ACTOR).newInstance(actor);
    }

    private static Method selector(Object parameter) throws ReflectiveOperationException {
        Method result = parameter.getClass().getDeclaredMethod("getMaterial");
        result.setAccessible(true);
        return result;
    }

    @SuppressWarnings("unchecked")
    private static List<Object> list(Object owner, String getter) throws ReflectiveOperationException {
        return (List<Object>)owner.getClass().getMethod(getter).invoke(owner);
    }

    private FootstepSurfaceProbe() throws ReflectiveOperationException {
        Class<?> world = type("zombie.iso.IsoWorld");
        world.getField("currentCell").set(world.getField("instance").get(null), cell);
        Class<?> mapType = type("zombie.iso.IsoChunkMap"), chunkType = type("zombie.iso.IsoChunk");
        Object map = CELL.getMethod("getChunkMap", int.class).invoke(cell, 0);
        int width = mapType.getField("chunkGridWidth").getInt(null);
        int stride = mapType.getField("CHUNK_SIZE_IN_SQUARES").getInt(null);
        x = (int)mapType.getMethod("getWorldXMinTiles").invoke(map) + (width / 2) * stride;
        y = (int)mapType.getMethod("getWorldYMinTiles").invoke(map) + (width / 2) * stride;
        Object chunk = chunkType.getConstructor(CELL).newInstance(cell);
        chunkType.getField("loaded").setBoolean(chunk, true);
        chunkType.getField("wx").setInt(chunk, Math.floorDiv(x, stride));
        chunkType.getField("wy").setInt(chunk, Math.floorDiv(y, stride));
        Array.set(mapType.getMethod("getChunks").invoke(map), (width / 2) * width + width / 2, chunk);
        square = SQUARE.getConstructor(CELL, type("zombie.iso.SliceY"), int.class, int.class, int.class)
                .newInstance(cell, null, x, y, 0);
        mapType.getMethod("setGridSquare", SQUARE, int.class, int.class, int.class)
                .invoke(map, square, x, y, 0);
        field(SQUARE, "hasSetIsoWorldRegion").setBoolean(square, true);
        Object properties = SQUARE.getMethod("getProperties").invoke(square);
        Class<?> flags = type("zombie.iso.SpriteDetails.IsoFlagType");
        for (String flag : List.of("solidfloor", "exterior")) {
            properties.getClass().getMethod("set", flags).invoke(properties, flags.getField(flag).get(null));
        }
        type("zombie.core.PerformanceSettings").getField("fboRenderChunk").setBoolean(null, false);
        snowGrid = makeSnowGrid();
        Class<?> puddles = type("zombie.iso.IsoPuddles");
        Object weather = allocate(puddles);
        field(puddles, "puddlesSize").set(weather, type("zombie.iso.IsoPuddles$PuddlesFloat")
                .getConstructor().newInstance());
        field(puddles, "instance").set(null, weather);
        // Match the square's weather-cache key so the supplied raw float reaches the selector.
        Object core = type("zombie.core.Core").getMethod("getInstance").invoke(null);
        Object frame = type("zombie.iso.IsoCamera").getField("frameState").get(null);
        float cacheKey = (int)core.getClass().getMethod("getPerfPuddles").invoke(core)
                + frame.getClass().getField("offscreenWidth").getInt(frame);
        field(SQUARE, "puddlesCacheSize").setFloat(square, cacheKey);

        List<String> aliases = new ArrayList<>(List.of(materials()));
        aliases.addAll(List.of("invalid_probe", "wood", ""));
        aliases.add(null); // Synthetic tagged-null alias, distinct from a missing property.
        HashMap<String, ArrayList<String>> propertiesByName = new HashMap<>();
        propertiesByName.put((String)PROP.getMethod("getName").invoke(material), new ArrayList<>(aliases));
        Class<?> table = type("zombie.core.TilePropertyAliasMap");
        table.getMethod("Generate", HashMap.class).invoke(table.getField("instance").get(null), propertiesByName);
        field(ACTOR, "characterTraits").set(actor, type("zombie.characters.traits.CharacterTraits").getConstructor().newInstance());
        setListeners(1, 1f, "self");
    }

    private Object makeSnowGrid() throws ReflectiveOperationException {
        Class<?> gridType = type("zombie.iso.IsoCell$SnowGrid");
        Object grid = allocate(gridType);
        field(gridType, "this$0").set(grid, cell);
        field(gridType, "w").setInt(grid, 1);
        field(gridType, "h").setInt(grid, 1);
        Class<?> texture = type("zombie.core.textures.Texture");
        Object marker = allocate(texture);
        Object tiles = Array.newInstance(texture, 1, 1, 1);
        Array.set(Array.get(Array.get(tiles, 0), 0), 0, marker);
        field(gridType, "grid").set(grid, tiles);
        Class<?> tilesType = type("zombie.iso.IsoCell$SnowGridTiles");
        Object set = tilesType.getConstructor(CELL, byte.class).newInstance(cell, (byte)1);
        Method add = tilesType.getDeclaredMethod("add", texture);
        add.setAccessible(true);
        add.invoke(set, marker);
        field(CELL, "snowGridTilesSquare").set(cell, set);
        return grid;
    }

    private static String[] materials() {
        return Arrays.stream(type("zombie.audio.parameters.ParameterFootstepMaterial$FootstepMaterial")
                .getEnumConstants()).map(v -> ((Enum<?>)v).name()).toArray(String[]::new);
    }

    private void setListeners(int count, float z, String... slots) throws ReflectiveOperationException {
        field(fmod.getClass(), "numListeners").setInt(fmod, count);
        PERSON.getField("numPlayers").setInt(null, slots.length);
        PERSON.getMethod("setZ", float.class).invoke(actor, z);
        Arrays.fill(listeners, null);
        for (int i = 0; i < slots.length; i++) {
            String slot = slots[i];
            if (slot.equals("null")) continue;
            if (slot.equals("self")) { listeners[i] = actor; continue; }
            Object other = allocate(PERSON);
            Object traits = type("zombie.characters.traits.CharacterTraits").getConstructor().newInstance();
            field(ACTOR, "characterTraits").set(other, traits);
            if (slot.startsWith("deaf")) {
                traits.getClass().getMethod("set", TRAIT, boolean.class)
                        .invoke(traits, TRAIT.getField("DEAF").get(null), true);
            }
            PERSON.getMethod("setZ", float.class).invoke(other, Float.parseFloat(slot.split(":")[1]));
            listeners[i] = other;
        }
    }

    private record TileObject(String material, String tileset, boolean stair, boolean dropped, boolean sprite) {
        static TileObject tile(String material, String tileset) { return new TileObject(material, tileset, false, false, true); }
    }

    private Object makeObject(TileObject spec) throws ReflectiveOperationException {
        Object item = allocate(spec.dropped ? ITEM : OBJECT);
        if (!spec.sprite) return item;
        Object sprite = SPRITE.getConstructor().newInstance();
        OBJECT.getField("sprite").set(item, sprite);
        SPRITE.getField("tilesetName").set(sprite, spec.tileset);
        if (spec.stair) {
            Class<?> kind = type("zombie.iso.SpriteDetails.IsoObjectType");
            OBJECT.getMethod("setType", kind).invoke(item, kind.getField("stairsMW").get(null));
        }
        if (spec.material != null) {
            Object props = SPRITE.getMethod("getProperties").invoke(sprite);
            String tag = spec.material.equals(NULL_ALIAS) ? null : spec.material;
            props.getClass().getMethod("set", PROP, String.class).invoke(props, material, tag);
            if (!(boolean)props.getClass().getMethod("has", PROP).invoke(props, material)
                    || !Objects.equals(tag, props.getClass().getMethod("get", PROP).invoke(props, material))) {
                throw new IllegalStateException("Unregistered fixture material: " + spec.material);
            }
        }
        return item;
    }

    private String listenerInputs() throws ReflectiveOperationException {
        int count = (int)fmod.getClass().getMethod("getNumListeners").invoke(fmod);
        int length = PERSON.getField("numPlayers").getInt(null);
        List<String> players = new ArrayList<>();
        for (int i = 0; i < length; i++) {
            Object local = listeners[i];
            if (local == null) {
                players.add("null");
                continue;
            }
            float z = (float)PERSON.getMethod("getZ").invoke(local);
            boolean deaf = (boolean)PERSON.getMethod("hasTrait", TRAIT)
                    .invoke(local, TRAIT.getField("DEAF").get(null));
            players.add(String.format(Locale.ROOT, "{\"is_self\":%b,\"deaf\":%b,\"z\":\"%08x\"}",
                    local == actor, deaf, Float.floatToRawIntBits(z)));
        }
        float z = (float)PERSON.getMethod("getZ").invoke(actor);
        return String.format(Locale.ROOT, "\"listener_count\":%d,\"actor_z\":\"%08x\",\"players\":[%s]",
                count, Float.floatToRawIntBits(z), String.join(",", players));
    }

    private static String quote(String text) { return "\"" + text + "\""; }

    private void observe(String id, boolean listenerBelow, boolean snow, boolean brokenGlass, float puddles,
                         boolean hasSquare, TileObject... stack) throws ReflectiveOperationException {
        PERSON.getMethod("setCurrent", SQUARE).invoke(actor, hasSquare ? square : null);
        field(CELL, "snowGridCur").set(cell, snow ? snowGrid : null);
        field(SQUARE, "puddlesCacheLevel").setFloat(square, puddles);
        List<Object> objects = list(square, "getObjects"), special = list(square, "getSpecialObjects");
        objects.clear();
        special.clear();
        if (brokenGlass) special.add(glass);
        List<String> tagged = new ArrayList<>(), tilesets = new ArrayList<>();
        boolean stairs = false;
        for (TileObject spec : stack) {
            Object item = makeObject(spec);
            objects.add(item);
            Object sprite = OBJECT.getMethod("getSprite").invoke(item);
            if (sprite != null) {
                String tileset = (String)SPRITE.getField("tilesetName").get(sprite);
                if (tileset != null) tilesets.add(quote(tileset));
            }
            Object properties = OBJECT.getMethod("getProperties").invoke(item);
            if (ITEM.isInstance(item) || properties == null) continue;
            if ((boolean)properties.getClass().getMethod("has", PROP).invoke(properties, material)) {
                String tag = (String)properties.getClass().getMethod("get", PROP).invoke(properties, material);
                tagged.add(tag == null ? "null" : quote(tag));
            }
            stairs |= (boolean)OBJECT.getMethod("isStairsObject").invoke(item);
        }
        if (hasSquare) {
            boolean observedSnow = (boolean)CELL.getMethod("gridSquareIsSnow", int.class, int.class, int.class)
                    .invoke(cell, x, y, 0);
            float observedWater = (float)SQUARE.getMethod("getPuddlesInGround").invoke(square);
            if (observedSnow != snow || Float.floatToRawIntBits(observedWater) != Float.floatToRawIntBits(puddles)) {
                throw new IllegalStateException("Unconfirmed weather on " + id + ": " + observedSnow + ", " + observedWater);
            }
        }
        String baseName = ((Enum<?>)baseValue.invoke(base)).name();
        String overlayName = ((Enum<?>)overlayValue.invoke(overlay)).name();
        System.out.printf(Locale.ROOT,
            "{\"family\":\"footstep_surface\",\"case\":\"%s\",\"input\":{%s,\"listener_below\":%b,"
            + "\"snow\":%b,\"stairs\":%b,\"materials\":[%s],\"broken_glass\":%b,\"tilesets\":[%s],"
            + "\"puddles\":\"%08x\"},\"expected\":{\"base\":\"%s\",\"overlay\":\"%s\"}}%n",
            id, listenerInputs(), listenerBelow, snow, stairs, String.join(",", tagged), brokenGlass, String.join(",", tilesets),
            Float.floatToRawIntBits(puddles), baseName, overlayName);
    }

    private void propertyCases() throws ReflectiveOperationException {
        List<String> tags = new ArrayList<>(List.of(materials()));
        tags.addAll(List.of("invalid_probe", "wood", ""));
        int index = 0;
        for (String tag : tags) {
            for (boolean stair : List.of(false, true)) {
                TileObject item = new TileObject(tag, null, stair, false, true);
                for (boolean snow : List.of(false, true)) {
                    observe("property-" + ++index, false, snow, false, 0, true, item);
                }
            }
        }
    }

    private void objectOrderCases() throws ReflectiveOperationException {
        TileObject wood = TileObject.tile("Wood", null), metal = TileObject.tile("Metal", null);
        TileObject invalid = TileObject.tile("invalid_probe", null);
        TileObject stair = new TileObject(null, null, true, false, true);
        TileObject dropped = new TileObject("Carpet", "trash_01", true, true, true);
        TileObject taggedNull = TileObject.tile(NULL_ALIAS, null);
        TileObject noSprite = new TileObject(null, null, false, false, false);
        List<List<TileObject>> stacks = List.of(List.of(wood, metal), List.of(metal, wood), List.of(wood, invalid),
            List.of(invalid, wood), List.of(stair), List.of(wood, dropped), List.of(stair, wood, invalid),
            List.of(invalid, noSprite, dropped), List.of(dropped), List.of(noSprite), List.of(),
            List.of(wood, taggedNull), List.of(taggedNull, metal), List.of(stair, metal, taggedNull));
        for (int i = 0; i < stacks.size(); i++) {
            observe("object-order-" + i, false, false, false, 0f, true, stacks.get(i).toArray(TileObject[]::new));
        }
    }

    private void debrisCases() throws ReflectiveOperationException {
        List<String[]> debris = List.of(new String[]{}, new String[]{"d_trash_1"}, new String[]{"trash_01"},
            new String[]{"d_floorleaves_1"}, new String[]{"unknown", "trash_01", "d_floorleaves_1"},
            new String[]{"unknown", "d_floorleaves_1", "d_trash_1"}, new String[]{null, "unknown"});
        float[] water = {Float.NEGATIVE_INFINITY, -1f, -0f, 0f, Float.MIN_VALUE,
            Math.nextDown(.1f), .1f, Math.nextUp(.1f), Math.nextDown(.5f), .5f, Math.nextUp(.5f),
            Float.POSITIVE_INFINITY, Float.NaN, Float.intBitsToFloat(0xffc00021)};
        for (int i = 0; i < debris.size(); i++) {
            TileObject[] items = Arrays.stream(debris.get(i)).map(s -> TileObject.tile(null, s)).toArray(TileObject[]::new);
            for (int j = 0; j < water.length; j++) {
                for (boolean glass : List.of(false, true)) {
                    observe("debris-" + i + "-float-" + j + "-glass-" + glass, false, false, glass, water[j], true, items);
                }
            }
        }
    }

    private void listenerCases() throws ReflectiveOperationException {
        TileObject metal = TileObject.tile("Metal", null);
        record ListenerCase(int count, float z, boolean below, String... slots) {}
        List<ListenerCase> arrangements = List.of(
            new ListenerCase(0, 1f, false, "other:0"), new ListenerCase(2, 1f, false, "other:0"),
            new ListenerCase(1, 1f, false, "self"), new ListenerCase(1, 1f, true, "other:0"),
            new ListenerCase(1, 1f, true, "null", "self", "deaf:0", "other:0.9"),
            new ListenerCase(1, 1f, false, "other:1.5", "other:0"),
            new ListenerCase(1, 1f, true, "other:0", "other:1.5"),
            new ListenerCase(1, -.01f, false, "other:-0.99"),
            new ListenerCase(1, 0f, true, "other:-0.001"),
            new ListenerCase(1, 1f, false, "deaf:0", "null"));
        for (int i = 0; i < arrangements.size(); i++) {
            ListenerCase test = arrangements.get(i);
            setListeners(test.count, test.z, test.slots);
            for (boolean snow : List.of(false, true)) {
                observe("listener-" + i + "-snow-" + snow, test.below, snow, true, 1f, true, metal);
            }
            observe("listener-" + i + "-no-square", test.below, false, false, 0f, false);
        }
    }

    public static void main(String[] args) throws ReflectiveOperationException {
        BuildingDistanceProbe.initialize();
        FootstepSurfaceProbe probe = new FootstepSurfaceProbe();
        probe.propertyCases();
        probe.objectOrderCases();
        probe.debrisCases();
        probe.listenerCases();
    }
}
