import java.lang.reflect.Field;
import java.util.List;
import java.util.TreeSet;

/** Measure the installed registry and its normal placement predicate on controlled table sites. */
public final class TableSettingProbe {
    private static Field declared(Class<?> owner, String name) throws ReflectiveOperationException {
        Field field = owner.getDeclaredField(name);
        field.setAccessible(true);
        return field;
    }

    public static void main(String[] args) throws ReflectiveOperationException {
        Class<?> base = Class.forName("zombie.randomizedWorld.randomizedBuilding.TableStories.RBTableStoryBase");
        base.getMethod("initStories").invoke(null);
        Object weighted = base.getField("ALL_STORIES").get(null);
        List<?> settings = (List<?>) declared(weighted.getClass(), "list").get(weighted);
        Object weights = declared(weighted.getClass(), "weight").get(weighted);
        Field second = declared(base, "table2");
        var labels = new TreeSet<String>();
        for (Object setting : settings) {
            for (Object label : (List<?>) declared(base, "rooms").get(setting)) {
                labels.add((String) label);
            }
        }
        labels.add("bathroom");
        labels.add("hotelroom");

        Class<?> grid = Class.forName("zombie.iso.IsoGridSquare");
        Class<?> area = Class.forName("zombie.iso.areas.IsoRoom");
        Class<?> cell = Class.forName("zombie.iso.IsoCell");
        Class<?> item = Class.forName("zombie.iso.IsoObject");
        Class<?> sprite = Class.forName("zombie.iso.sprite.IsoSprite");
        Object world = cell.getConstructor(int.class, int.class).newInstance(16, 16);
        var makeSquare = grid.getConstructor(cell, Class.forName("zombie.iso.SliceY"), int.class, int.class, int.class);
        Object room = area.getConstructor().newInstance();
        Object table = item.getConstructor().newInstance();
        Object wallObject = item.getConstructor().newInstance();
        Object wallSprite = sprite.getConstructor().newInstance();
        sprite.getField("cutN").setBoolean(wallSprite, true);
        item.getField("sprite").set(wallObject, wallSprite);
        var valid = base.getMethod("isValid", grid, boolean.class);
        System.out.println("setting,weight,room,second_table,wall,accepted");
        for (int w = 0; w <= 1; w++) {
            Object square = makeSquare.newInstance(world, null, w, 0, 0);
            if (w == 1) {
                Object objects = grid.getMethod("getObjects").invoke(square);
                List.class.getMethod("add", Object.class).invoke(objects, wallObject);
            }
            if (!Boolean.valueOf(w == 1).equals(grid.getMethod("getWallFull").invoke(square))) {
                throw new AssertionError("Incorrect wall fixture");
            }
            grid.getField("roomId").setLong(square, 1L);
            grid.getMethod("setRoom", area).invoke(square, room);
            if (grid.getMethod("getRoom").invoke(square) != room) {
                throw new AssertionError("Room is detached from its square");
            }
            for (String label : labels) {
                area.getField("roomDef").set(room, label);
                for (int t = 0; t <= 1; t++) {
                    for (int i = 0; i < settings.size(); i++) {
                        Object setting = settings.get(i);
                        Object weight = weights.getClass().getMethod("get", int.class).invoke(weights, i);
                        second.set(setting, t == 1 ? table : null);
                        System.out.printf("%s,%s,%s,%d,%d,%s%n", setting.getClass().getSimpleName(),
                                weight, label, t, w, valid.invoke(setting, square, false));
                    }
                }
            }
        }
    }
}
