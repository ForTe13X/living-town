import java.lang.reflect.Constructor;
import java.lang.reflect.Method;
import java.util.HashSet;
import java.util.Set;

/** Measure the room-area input used by the installed audio parameter on synthetic rectangles. */
public class RoomAreaProbe {
    public static void main(String[] args) throws ReflectiveOperationException {
        Class<?> type = Class.forName("zombie.iso.RoomDef");
        Constructor<?> rectangle = Class.forName("zombie.iso.RoomDef$RoomRect")
            .getConstructor(int.class, int.class, int.class, int.class);
        Method add = java.util.ArrayList.class.getMethod("add", Object.class);
        int[][][] cases = {
            {}, {{0, 0, 4, 3}}, {{0, 0, 4, 3}, {4, 0, 3, 3}},
            {{0, 0, 4, 3}, {2, 1, 3, 2}}, {{-2, -5, 3, 3}, {-2, -5, 3, 3}},
        };
        System.out.println("case,rectangles,sum_area,union_area,runtime_area");
        for (int i = 0; i < cases.length; i++) {
            Object room = type.getConstructor().newInstance();
            Object rects = type.getMethod("getRects").invoke(room);
            Set<Long> union = new HashSet<>();
            int sum = 0;
            for (int[] r : cases[i]) {
                add.invoke(rects, rectangle.newInstance(r[0], r[1], r[2], r[3]));
                sum += r[2] * r[3];
                for (int x = r[0]; x < r[0] + r[2]; x++) {
                    for (int y = r[1]; y < r[1] + r[3]; y++) {
                        union.add(((long)x << 32) | Integer.toUnsignedLong(y));
                    }
                }
            }
            type.getMethod("CalculateBounds").invoke(room);
            int actual = (int) type.getMethod("getArea").invoke(room);
            System.out.printf("%d,%d,%d,%d,%d%n", i, cases[i].length, sum, union.size(), actual);
        }
    }
}
