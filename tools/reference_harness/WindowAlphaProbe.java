import java.lang.reflect.Array;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;

/** Call the installed window renderer with controlled sight, cutaway and camera inputs. */
public final class WindowAlphaProbe {
    private final Class<?> tile = Class.forName("zombie.iso.IsoGridSquare");
    private final Class<?> person = Class.forName("zombie.characters.IsoPlayer");
    private final Class<?> object = Class.forName("zombie.iso.IsoObject");
    private final Class<?> renderer = Class.forName("zombie.iso.fboRenderChunk.FBORenderCell");
    private final Object renderCell = renderer.getField("instance").get(null);
    private final Method calculate = renderer.getMethod("calculateWindowTargetAlpha",
            int.class, object, tile, boolean.class);
    private final Object pane = object.getConstructor().newInstance();
    private final Object players = person.getField("players").get(null);
    private final Object owner, neighbor, player;
    private boolean seen;
    private float darkness;
    private int cases;

    private WindowAlphaProbe() throws Exception {
        Class<?> cellType = Class.forName("zombie.iso.IsoCell");
        Object cell = cellType.getConstructor(int.class, int.class).newInstance(64, 64);
        var ctor = tile.getConstructor(cellType, Class.forName("zombie.iso.SliceY"), int.class, int.class, int.class);
        owner = ctor.newInstance(cell, null, 0, 0, 0);
        neighbor = ctor.newInstance(cell, null, 1, 0, 0);
        object.getMethod("setSquare", tile).invoke(pane, owner);
        Class<?> lighting = Class.forName("zombie.iso.IsoGridSquare$ILighting");
        Object observer = Proxy.newProxyInstance(lighting.getClassLoader(), new Class<?>[]{lighting},
            (proxy, method, args) -> switch (method.getName()) {
                case "bSeen" -> seen;
                case "darkMulti" -> darkness;
                default -> throw new AssertionError("Unexpected external input: " + method);
            });
        Array.set(tile.getField("lighting").get(neighbor), 0, observer);
        Class.forName("zombie.core.PerformanceSettings").getField("fboRenderChunk").setBoolean(null, true);
        // Only getX and getY are consumed. Leave unrelated animation, sound and path services uninitialized.
        Class<?> allocation = Class.forName("sun.misc.Unsafe");
        var field = allocation.getDeclaredField("theUnsafe");
        field.setAccessible(true);
        player = allocation.getMethod("allocateInstance", Class.class).invoke(field.get(null), person);
    }

    private static String bits(float v) {
        return "\"" + BuildingDistanceProbe.bits(v) + "\"";
    }

    private void observe(int flags, boolean north, float previous, int other, float dark, float[] position)
            throws Exception {
        seen = other == 3;
        darkness = dark;
        Object opposite = switch (other) {
            case 0 -> null;
            case 1 -> owner;
            default -> neighbor;
        };
        Array.set(players, 0, position == null ? null : player);
        String delta = "null";
        if (position != null) {
            person.getMethod("setX", float.class).invoke(player, position[0]);
            person.getMethod("setY", float.class).invoke(player, position[1]);
            delta = "[" + bits(position[0] - 0.5f) + "," + bits(position[1] - 0.5f) + "]";
        }
        tile.getMethod("setPlayerCutawayFlag", int.class, int.class, long.class).invoke(owner, 0, flags, 0L);
        object.getMethod("setTargetAlpha", int.class, float.class).invoke(pane, 0, previous);
        float result = (float)calculate.invoke(renderCell, 0, pane, opposite, north);
        System.out.printf("{\"family\":\"window_alpha\",\"case\":\"window-%05d\","
                + "\"input\":{\"previous\":%s,\"opposite\":%s,\"cutaway\":%b,\"delta\":%s},"
                + "\"expected\":{\"alpha\":%s}}%n",
                ++cases, bits(previous), seen ? bits(darkness) : "null",
                (flags & (north ? 1 : 2)) != 0, delta, bits(result));
    }

    public static void main(String[] args) throws Exception {
        BuildingDistanceProbe.initialize();
        WindowAlphaProbe probe = new WindowAlphaProbe();
        float[][] positions = {null, {.5f, .5f}, {1.73f, -2.11f}, {3.5f, 4.5f},
                {Math.nextDown(5.5f), .5f}, {Math.nextUp(5.5f), .5f}, {-18.5f, 6.25f}};
        for (int flag = 0; flag < 4; flag++) {
            for (boolean north : new boolean[]{false, true}) {
                for (float alpha : new float[]{0, Math.nextDown(.0001f), .0001f, Math.nextUp(.0001f), 1}) {
                    for (int side = 0; side < 4; side++) {
                        float[] darkness = side == 3
                                ? new float[]{0, .07f, Math.nextDown(.375f), .375f, Math.nextUp(.375f), 1}
                                : new float[]{0};
                        for (float dark : darkness) {
                            for (float[] position : positions) {
                                probe.observe(flag, north, alpha, side, dark, position);
                            }
                        }
                    }
                }
            }
        }
    }
}
