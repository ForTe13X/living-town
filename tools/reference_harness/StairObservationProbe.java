import java.lang.reflect.Field;
import java.lang.reflect.Method;

/** Read heights and support decisions from actual square methods on synthetic, initialized tiles. */
public final class StairObservationProbe {
    private static final float[] COORD = {-4, -0.0f, 0, 0.01f, 0.125f, 0.25f, 0.3333f,
        Math.nextDown(0.5f), 0.5f, 0.6666f, 0.9f, Math.nextDown(1.0f), 1, 2,
        Float.NaN, Float.POSITIVE_INFINITY};
    private static final String[] TREADS = {"stairsTN","stairsTW","stairsMN","stairsMW","stairsBN","stairsBW"};
    private static final String[] SLOPES = {null,"N","S","W","E","NE"};
    private final Class<?> cell = Class.forName("zombie.iso.IsoCell");
    private final Class<?> type = Class.forName("zombie.iso.IsoGridSquare");
    private final Class<?> flags = Class.forName("zombie.iso.SpriteDetails.IsoFlagType");
    private final Class<?> properties = Class.forName("zombie.core.properties.PropertyContainer");
    private final Object grid = cell.getConstructor(int.class,int.class).newInstance(32,32);
    private final Object solidFloor = flags.getField("solidfloor").get(null);
    private final Field chunk = Class.forName("zombie.core.PerformanceSettings").getField("fboRenderChunk");
    private final Field kinds = type.getField("hasTypes");
    private final Field cached = type.getField("solidFloorCached"), solid = type.getField("solidFloor");
    private final Method height = type.getMethod("getApparentZ",float.class,float.class);
    private final Method support = type.getMethod("TreatAsSolidFloor");
    private final Field slopeDir = access("slopedSurfaceDirection"), low = access("slopedSurfaceHeightMin"),
        high = access("slopedSurfaceHeightMax"), initialized = access("surfaceFlags");
    private final long[] types = new long[TREADS.length];
    private int sequence;

    private Field access(String name) throws ReflectiveOperationException {
        Field f = properties.getDeclaredField(name);
        f.setAccessible(true);
        return f;
    }

    private StairObservationProbe() throws ReflectiveOperationException {
        Class<?> objectType = Class.forName("zombie.iso.SpriteDetails.IsoObjectType");
        for (int i=0; i<TREADS.length; i++) {
            int index = (int)objectType.getMethod("index").invoke(objectType.getField(TREADS[i]).get(null));
            types[i] = 1L << index;
        }
    }

    private Object square(int z) throws ReflectiveOperationException {
        return type.getConstructor(cell, Class.forName("zombie.iso.SliceY"), int.class,int.class,int.class)
            .newInstance(grid,null,12,12,z);
    }

    private void setTreads(Object square, int mask) throws IllegalAccessException {
        long bits = 0;
        for (int i=0; i<types.length; i++) if ((mask & (1<<i)) != 0) bits |= types[i];
        kinds.setLong(square,bits);
    }

    private void setSlope(Object square,int dir,int min,int max) throws ReflectiveOperationException {
        Object props = type.getMethod("getProperties").invoke(square);
        initialized.setByte(props,(byte)1);
        slopeDir.set(props, dir==0 ? null : Class.forName("zombie.iso.IsoDirections").getField(SLOPES[dir]).get(null));
        low.setByte(props,(byte)min);
        high.setByte(props,(byte)max);
    }

    private void heights(Object square, int z, int mask, boolean fbo, int dir, int min, int max)
            throws ReflectiveOperationException {
        setTreads(square,mask);
        chunk.setBoolean(null,fbo);
        setSlope(square,dir,min,max);
        for (int i=0; i<COORD.length; i++) {
            float x=COORD[i], y=COORD[(5*i+3)%COORD.length];
            float value=(float)height.invoke(square,x,y);
            System.out.printf("{\"family\":\"stair_height\",\"case\":\"stair-%d\",\"input\":{"
                + "\"level\":%d,\"mask\":%d,\"chunk\":%b,\"direction\":%d,\"low\":%d,\"high\":%d,"
                + "\"x\":\"%08x\",\"y\":\"%08x\"},\"expected\":{\"z\":\"%08x\"}}%n",
                ++sequence,z,mask,fbo,dir,min,max,Float.floatToRawIntBits(x),Float.floatToRawIntBits(y),Float.floatToRawIntBits(value));
        }
    }

    private void floors() throws ReflectiveOperationException {
        Object square=square(6), props=type.getMethod("getProperties").invoke(square);
        for (int mask=0; mask<64; mask++) {
            setTreads(square,mask);
            for(boolean floor:new boolean[]{false,true}) {
                properties.getMethod(floor?"set":"unset", flags).invoke(props,solidFloor);
                for(boolean slope:new boolean[]{false,true}) {
                    setSlope(square,slope?1:0,0,100);
                    for(Boolean known:new Boolean[]{null, false, true}) {
                        cached.setBoolean(square,known!=null);
                        solid.setBoolean(square,Boolean.TRUE.equals(known));
                        boolean result=(boolean)support.invoke(square);
                        System.out.printf("{\"family\":\"square_floor_support\",\"case\":\"floor-%d\",\"input\":{"
                            + "\"mask\":%d,\"solid\":%b,\"slope\":%b,\"cached\":%s},"
                            + "\"expected\":{\"supported\":%b,\"cached\":%b}}%n",
                            ++sequence,mask,floor,slope,known,result,cached.getBoolean(square));
                    }
                }
            }
        }
    }

    public static void main(String[] args) throws ReflectiveOperationException {
        BuildingDistanceProbe.initialize();
        StairObservationProbe probe=new StairObservationProbe();
        for(int z:new int[]{-3,0,6,25}) {
            Object square=probe.square(z);
            for(boolean fbo:new boolean[]{false,true}) {
                for(int mask=0;mask<64;mask++) probe.heights(square,z,mask,fbo,0,0,0);
                for(int dir=1;dir<SLOPES.length;dir++) for(int mask:new int[]{0,16}) {
                    for(int[] range:new int[][]{{0,100},{25,85},{-30,110}})
                        probe.heights(square,z,mask,fbo,dir,range[0],range[1]);
                }
            }
        }
        probe.floors();
    }
}
