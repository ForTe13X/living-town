import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.lang.invoke.MethodHandles;
import java.lang.invoke.MethodType;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.HexFormat;
import java.util.Random;

/** Observe the installed door constructor and state streams on synthetic sprites and grid squares. */
public final class DoorObservationProbe {
    private final Class<?> door = Class.forName("zombie.iso.objects.IsoDoor");
    private final Class<?> cell = Class.forName("zombie.iso.IsoCell");
    private final Class<?> square = Class.forName("zombie.iso.IsoGridSquare");
    private final Class<?> sprite = Class.forName("zombie.iso.sprite.IsoSprite");
    private final Object grid = cell.getConstructor(int.class, int.class).newInstance(64, 64);
    private final Object tile = square.getConstructor(cell, Class.forName("zombie.iso.SliceY"),
        int.class, int.class, int.class).newInstance(grid, null, 12, 12, 0);
    private final Class<?> manager = Class.forName("zombie.iso.sprite.IsoSpriteManager");
    private final Object sprites = manager.getField("instance").get(null);
    private final Object closed = manager.getMethod("AddSprite", String.class, int.class)
        .invoke(sprites, "synthetic_lodge_0", 80700);
    private final Object opened = manager.getMethod("AddSprite", String.class, int.class)
        .invoke(sprites, "synthetic_lodge_2", 80702);
    private final Constructor<?> construct = door.getConstructor(cell, square, sprite, boolean.class);
    private final Method setOpen = door.getMethod("setOpen", boolean.class);
    private final Method setKey = door.getMethod("setKeyId", int.class);
    private final Method saveState = door.getMethod("saveState", ByteBuffer.class);
    private final Method loadState = door.getMethod("loadState", ByteBuffer.class);
    private final Method save = door.getMethod("save", ByteBuffer.class, boolean.class);
    private final Field locked = door.getField("locked"), keyed = door.getField("lockedByKey");
    private final Object options = Class.forName("zombie.SandboxOptions").getField("instance").get(null);
    private final Object frequency = options.getClass().getField("lockedHouses").get(options);
    private final Field rng = Class.forName("zombie.core.random.RandAbstract").getDeclaredField("rand");
    private final Object standard = Class.forName("zombie.core.random.RandStandard").getField("INSTANCE").get(null);
    private int sequence;

    private DoorObservationProbe() throws ReflectiveOperationException {
        rng.setAccessible(true);
        sprite.getMethod("setName", String.class).invoke(closed, "synthetic_lodge_0");
        sprite.getMethod("setName", String.class).invoke(opened, "synthetic_lodge_2");
    }

    private static final class Draws extends Random {
        private static final long serialVersionUID = 1L;
        private final int percent, third;
        int hundreds, thirds;
        Draws(int percent, int third) { this.percent = percent; this.third = third; }
        @Override public int nextInt(int n) {
            if (n == 100) { hundreds++; return percent; }
            if (n == 3) { thirds++; return third; }
            throw new IllegalStateException("Unexpected random bound " + n);
        }
    }

    private void locks(boolean forced, boolean startsOpen) throws ReflectiveOperationException {
        Object sample = startsOpen ? opened : closed;
        Object properties = sprite.getMethod("getProperties").invoke(sample);
        Class<?> flags = Class.forName("zombie.iso.SpriteDetails.IsoFlagType");
        if (startsOpen) {
            properties.getClass().getMethod("set", flags).invoke(properties, flags.getField("open").get(null));
        }
        if (forced) {
            properties.getClass().getMethod("set", String.class, String.class).invoke(properties, "forceLocked", "yes");
        } else {
            properties.getClass().getMethod("unset", String.class).invoke(properties, "forceLocked");
        }
        if (!Boolean.valueOf(forced).equals(properties.getClass().getMethod("has", String.class).invoke(properties, "forceLocked"))) {
            throw new IllegalStateException("Synthetic forced-door property not installed");
        }
        Method select = frequency.getClass().getMethod("setValue", int.class);
        for (int option = 1; option <= 6; option++) {
            select.invoke(frequency, option);
            for (int roll = 0; roll < 100; roll++) {
                for (int keyRoll = 0; keyRoll < 3; keyRoll++) {
                    Draws draws = new Draws(roll, keyRoll);
                    rng.set(standard, draws);
                    Object d = construct.newInstance(grid, tile, sample, false);
                    if (!Boolean.valueOf(startsOpen).equals(door.getMethod("isOpen").invoke(d))) {
                        throw new IllegalStateException("Unexpected starting sprite state");
                    }
                    System.out.printf("{\"family\":\"door_lock\",\"case\":\"lock-%04d\","
                        + "\"input\":{\"option\":%d,\"percent\":%d,\"third\":%d,\"forced\":%b,\"open\":%b},"
                        + "\"expected\":{\"locked\":%b,\"keyed\":%b,\"percent_draws\":%d,\"third_draws\":%d}}%n",
                        ++sequence, option, roll, keyRoll, forced, startsOpen, locked.getBoolean(d), keyed.getBoolean(d),
                        draws.hundreds, draws.thirds);
                }
            }
        }
    }

    private static String bytes(ByteBuffer b, int start) {
        return HexFormat.of().formatHex(b.array(), start, b.position());
    }

    private void stateStreams(ByteOrder order) throws ReflectiveOperationException {
        frequency.getClass().getMethod("setValue", int.class).invoke(frequency, 1);
        Object d = construct.newInstance(grid, tile, closed, false);
        for (int key : new int[]{-7, 0, 1, 0x12345678, Integer.MAX_VALUE, Integer.MIN_VALUE}) {
            for (int open : new int[]{0, 1, 2, 255}) {
                for (int latch : new int[]{0, 1, 128}) {
                    for (int byKey : new int[]{0, 1, 254}) {
                        ByteBuffer input = ByteBuffer.allocate(12).order(order);
                        input.position(2);
                        input.put((byte)open).put((byte)latch).put((byte)byKey).putInt(key).position(2);
                        loadState.invoke(d, input);
                        ByteBuffer output = ByteBuffer.allocate(16).order(order);
                        Arrays.fill(output.array(), (byte)0xcd);
                        output.position(3);
                        saveState.invoke(d, output);
                        System.out.printf("{\"family\":\"door_state\",\"case\":\"door-%04d\","
                            + "\"input\":{\"open_byte\":%d,\"lock_byte\":%d,\"keyed_byte\":%d,\"key_id\":%d,\"little\":%b},"
                            + "\"expected\":{\"state_hex\":\"%s\",\"read\":%d,\"wrote\":%d}}%n",
                            ++sequence, open, latch, byKey, key, order == ByteOrder.LITTLE_ENDIAN, bytes(output, 3),
                            input.position()-2, output.position()-3);
                    }
                }
            }
        }
    }

    private void objectTail(ByteOrder order) throws Throwable {
        Object d = construct.newInstance(grid, tile, closed, false);
        Class<?> parent = door.getSuperclass();
        var baseSave = MethodHandles.privateLookupIn(door, MethodHandles.lookup())
            .findSpecial(parent, "save", MethodType.methodType(void.class, ByteBuffer.class, boolean.class), door)
            .bindTo(d);
        Field has = door.getDeclaredField("hasCurtain");
        Field inside = door.getDeclaredField("curtainInside");
        Field drawn = door.getDeclaredField("curtainOpen");
        for (Field field : new Field[]{has, inside, drawn}) { field.setAccessible(true); }
        for (int bits = 0; bits < 128; bits++) {
            boolean open = (bits & 1) != 0, shut = (bits & 2) != 0, north = (bits & 4) != 0;
            boolean byKey = (bits & 8) != 0, covers = (bits & 16) != 0;
            boolean roomSide = (bits & 32) != 0, pulled = (bits & 64) != 0;
            int hp = 500 - bits * 8, max = 800 + bits, keyId = 0x0f102030 - 0x1000000 * bits;
            setOpen.invoke(d, open); setKey.invoke(d, keyId);
            locked.setBoolean(d, shut); keyed.setBoolean(d, byKey);
            door.getField("north").setBoolean(d, north);
            door.getField("health").setInt(d, hp); door.getField("maxHealth").setInt(d, max);
            has.setBoolean(d, covers); inside.setBoolean(d, roomSide); drawn.setBoolean(d, pulled);
            door.getMethod("setOpenSprite", sprite).invoke(d, opened);
            ByteBuffer inherited = ByteBuffer.allocate(2048).order(order), complete = ByteBuffer.allocate(2048).order(order);
            baseSave.invoke(inherited, false);
            save.invoke(d, complete, false);
            int prefix = inherited.position();
            if (!Arrays.equals(inherited.array(), 0, prefix, complete.array(), 0, prefix)) {
                throw new IllegalStateException("Door prefix differs from the installed base serializer");
            }
            System.out.printf("{\"family\":\"door_object_tail\",\"case\":\"object-%04d\","
                + "\"input\":{\"open\":%b,\"locked\":%b,\"north\":%b,\"health\":%d,\"max_health\":%d,"
                + "\"closed_sprite\":%d,\"open_sprite\":%d,\"key_id\":%d,\"keyed\":%b,"
                + "\"curtain\":%b,\"inside\":%b,\"pulled\":%b,\"little\":%b},\"expected\":{\"tail_hex\":\"%s\"}}%n",
                ++sequence, open, shut, north, hp, max, sprite.getField("id").getInt(closed),
                sprite.getField("id").getInt(opened), keyId, byKey, covers, roomSide, pulled, order == ByteOrder.LITTLE_ENDIAN, bytes(complete, prefix));
        }
    }

    private void plainPrefix(ByteOrder order) throws Throwable {
        Object d = construct.newInstance(grid, tile, closed, false);
        var baseSave = MethodHandles.privateLookupIn(door, MethodHandles.lookup())
            .findSpecial(door.getSuperclass(), "save", MethodType.methodType(void.class, ByteBuffer.class, boolean.class), door)
            .bindTo(d);
        for (Object active : new Object[]{closed, opened}) {
            door.getField("sprite").set(d, active);
            for (boolean outline : new boolean[]{false, true}) {
                door.getMethod("setOutlineOnMouseover", boolean.class).invoke(d, outline);
                for (int key : new int[]{-1, 0, -2, 0x10203040, Integer.MAX_VALUE, Integer.MIN_VALUE}) {
                    setKey.invoke(d, key);
                    ByteBuffer bytes = ByteBuffer.allocate(2048).order(order);
                    baseSave.invoke(bytes, false);
                    System.out.printf("{\"family\":\"plain_door_prefix\",\"case\":\"base-%04d\","
                        + "\"input\":{\"current_sprite\":%d,\"outline_on_mouseover\":%b,\"key_id\":%d,\"little\":%b},"
                        + "\"expected\":{\"base_hex\":\"%s\"}}%n", ++sequence, sprite.getField("id").getInt(active),
                        outline, key, order == ByteOrder.LITTLE_ENDIAN, bytes(bytes, 0));
                }
            }
        }
    }

    public static void main(String[] args) throws Throwable {
        BuildingDistanceProbe.initialize();
        Class<?> fs = Class.forName("zombie.ZomboidFileSystem");
        Object base = fs.getField("base").get(fs.getField("instance").get(null));
        base.getClass().getMethod("set", java.io.File.class).invoke(base, new java.io.File("."));
        Class<?> alias = Class.forName("zombie.core.TilePropertyAliasMap");
        HashMap<String, ArrayList<String>> properties = new HashMap<>();
        properties.put("forceLocked", new ArrayList<>(Arrays.asList("yes")));
        alias.getMethod("Generate", HashMap.class).invoke(alias.getField("instance").get(null), properties);
        DoorObservationProbe probe = new DoorObservationProbe();
        for (boolean forced : new boolean[]{false, true}) {
            for (boolean open : new boolean[]{false, true}) {
                probe.locks(forced, open);
            }
        }
        for (ByteOrder order : new ByteOrder[]{ByteOrder.BIG_ENDIAN, ByteOrder.LITTLE_ENDIAN}) {
            probe.stateStreams(order);
            probe.objectTail(order);
            probe.plainPrefix(order);
        }
    }
}
