import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.List;

/** Compare installed room queries with an independent count of synthetic floor squares. */
public final class StudioRoomProbe {
    private static final int SUBJECT_LEVEL = 1;
    private static final List<List<Rectangle>> LAYOUTS = List.of(
        List.of(new Rectangle(-2, -1, 3, 2)),
        List.of(new Rectangle(-2, -1, 3, 2), new Rectangle(1, 0, 2, 3)),
        List.of(new Rectangle(-2, -1, 3, 2), new Rectangle(-1, -1, 3, 2)),
        List.of(new Rectangle(-2, -1, 1, 1), new Rectangle(2, 2, 1, 1))
    );

    private record Square(int x, int y) {}

    private record Rectangle(int x, int y, int width, int height) {
        boolean contains(Square square) {
            return x <= square.x && square.x < x + width
                && y <= square.y && square.y < y + height;
        }

        Rectangle withOneSquareBorder() {
            return new Rectangle(x - 1, y - 1, width + 2, height + 2);
        }
    }

    private record Query(Rectangle bounds, int level) {}

    private record Result(boolean inside, boolean adjacent, boolean overlaps, int fractionBits) {}

    private static List<Square> squaresIn(List<Rectangle> rectangles) {
        List<Square> squares = new ArrayList<>();
        // A square shared by two input rectangles contributes twice to the area sum.
        for (Rectangle rectangle : rectangles) {
            for (int x = rectangle.x; x < rectangle.x + rectangle.width; x++) {
                for (int y = rectangle.y; y < rectangle.y + rectangle.height; y++) {
                    squares.add(new Square(x, y));
                }
            }
        }
        return squares;
    }

    private static Result countSquares(List<Square> squares, Rectangle query, int level) {
        Square origin = new Square(query.x, query.y);
        Rectangle neighborhood = query.withOneSquareBorder();
        boolean inside = false;
        boolean adjacent = false;
        int overlappingSquares = 0;
        for (Square square : squares) {
            inside |= level == SUBJECT_LEVEL && square.equals(origin);
            adjacent |= neighborhood.contains(square);
            if (query.contains(square)) {
                overlappingSquares++;
            }
        }
        float fraction = (float) overlappingSquares / squares.size();
        return new Result(inside, adjacent, overlappingSquares > 0, Float.floatToRawIntBits(fraction));
    }

    /** Reflection keeps the installed game off the compiler classpath. */
    private static final class InstalledRooms {
        private final Object building;
        private final Constructor<?> roomConstructor;
        private final Constructor<?> rectangleConstructor;
        private final Field roomBuilding;
        private final Field roomLevel;
        private final Method getRects;
        private final Method append = List.class.getMethod("add", Object.class);
        private final Method calculateBounds;
        private final Method isInside;
        private final Method isAdjacent;
        private final Method overlaps;
        private final Method getAreaOverlapping;

        InstalledRooms() throws ReflectiveOperationException {
            Class<?> platform = Class.forName("se.krka.kahlua.j2se.J2SEPlatform");
            Class.forName("zombie.Lua.LuaManager").getField("platform")
                .set(null, platform.getConstructor().newInstance());
            Class<?> random = Class.forName("zombie.core.random.RandStandard");
            random.getMethod("init").invoke(random.getField("INSTANCE").get(null));

            building = Class.forName("zombie.iso.BuildingDef").getConstructor().newInstance();
            Class<?> room = Class.forName("zombie.iso.RoomDef");
            roomConstructor = room.getConstructor(long.class, String.class);
            rectangleConstructor = Class.forName("zombie.iso.RoomDef$RoomRect")
                .getConstructor(int.class, int.class, int.class, int.class);
            roomBuilding = room.getField("building");
            roomLevel = room.getField("level");
            getRects = room.getMethod("getRects");
            calculateBounds = room.getMethod("CalculateBounds");
            isInside = room.getMethod("isInside", int.class, int.class, int.class);
            isAdjacent = room.getMethod("isAdjacent", room);
            overlaps = room.getMethod("overlaps", room);
            getAreaOverlapping = room.getMethod("getAreaOverlapping",
                int.class, int.class, int.class, int.class);
        }

        Object create(int level, List<Rectangle> rectangles) throws ReflectiveOperationException {
            Object room = roomConstructor.newInstance(1L, "studio");
            roomBuilding.set(room, building);
            roomLevel.setInt(room, level);
            Object roomRectangles = getRects.invoke(room);
            for (Rectangle rectangle : rectangles) {
                Object entry = rectangleConstructor.newInstance(
                    rectangle.x, rectangle.y, rectangle.width, rectangle.height);
                append.invoke(roomRectangles, entry);
            }
            calculateBounds.invoke(room);
            return room;
        }

        Result query(Object subject, Rectangle query, int level) throws ReflectiveOperationException {
            Object otherRoom = create(level, List.of(query));
            boolean inside = (boolean) isInside.invoke(subject, query.x, query.y, level);
            boolean adjacent = (boolean) isAdjacent.invoke(subject, otherRoom);
            boolean overlapping = (boolean) overlaps.invoke(subject, otherRoom);
            float fraction = (float) getAreaOverlapping.invoke(
                subject, query.x, query.y, query.width, query.height);
            return new Result(inside, adjacent, overlapping, Float.floatToRawIntBits(fraction));
        }
    }

    private static List<Query> queryCases() {
        List<Query> cases = new ArrayList<>();
        for (int x = -4; x <= 4; x++) {
            for (int y = -3; y <= 4; y++) {
                Rectangle narrow = new Rectangle(x, y, 1, 2);
                Rectangle wide = new Rectangle(x, y, 3, 2);
                for (int level = -1; level <= 2; level++) {
                    cases.add(new Query(narrow, level));
                    cases.add(new Query(wide, level));
                }
            }
        }
        return cases;
    }

    private static void probeLayout(InstalledRooms rooms, int layout, List<Query> cases)
        throws ReflectiveOperationException {
        List<Rectangle> rectangles = LAYOUTS.get(layout);
        Object subject = rooms.create(SUBJECT_LEVEL, rectangles);
        List<Square> squares = squaresIn(rectangles);
        for (Query query : cases) {
            Rectangle bounds = query.bounds;
            Result expected = countSquares(squares, bounds, query.level);
            Result actual = rooms.query(subject, bounds, query.level);
            if (!actual.equals(expected)) {
                throw new IllegalStateException("Layout " + layout + ", " + query
                    + " expected " + expected + ", observed " + actual);
            }
            System.out.printf("%d,%d,%d,%d,%d,%d,%s,%s,%s,%08x%n", layout,
                bounds.x, bounds.y, query.level, bounds.width, bounds.height,
                actual.inside, actual.adjacent, actual.overlaps, actual.fractionBits);
        }
    }

    public static void main(String[] args) throws ReflectiveOperationException {
        InstalledRooms rooms = new InstalledRooms();
        List<Query> cases = queryCases();
        System.out.println("layout,x,y,z,width,height,inside,adjacent_xy,overlaps_xy,fraction_bits");
        for (int layout = 0; layout < LAYOUTS.size(); layout++) {
            probeLayout(rooms, layout, cases);
        }
    }
}
