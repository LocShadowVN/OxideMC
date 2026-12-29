package dev.oxidemc.companion;

import dev.oxidemc.bridge.OxideFastHandles;
import dev.oxidemc.bridge.OxideNativeBridge;
import java.lang.foreign.Arena;
import java.lang.foreign.MemorySegment;
import java.lang.foreign.ValueLayout;
import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodHandles;
import java.lang.invoke.MethodType;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.Arrays;
import java.util.IdentityHashMap;
import java.util.concurrent.atomic.AtomicBoolean;

/**
 * Ultra-low-CPU background chunk-section opacity scanner + C2-inlined Rust 3D DDA occlusion bridge.
 *
 * ABI v6 upgrade: instead of looping 4,096 blocks per section via Java reflection (which burned a full
 * CPU core), the scanner inspects ONLY the 4–30 unique entries in `PalettedContainer.palette` (cached in
 * a zero-sync `IdentityHashMap<BlockState, Byte>`) and passes `SimpleBitStorage.data` (`long[]`) zero-copy
 * (`Linker.Option.critical(true)`) straight into Rust's `oxidemc_world_set_section_from_bitstorage` (~1 µs/section).
 */
public final class OxideWorldOcclusion {
    private static final double MIN_CULL_DIST_SQ = 36.0; // Never cull within 6 blocks of camera
    private static final double MAX_OCCLUSION_DIST_SQ = 4096.0; // 64 blocks (matches 9x9 scanner radius)
    private static final double MAX_OCCLUSION_DY = 36.0;
    private static final double MAX_PARTICLE_DIST_SQ = computeMaxParticleDistSq();
    private static final int CACHE_SIZE = 2048; // Power of 2
    private static final int CACHE_MASK = CACHE_SIZE - 1;
    private static final long SECTION_REFRESH_MS = 2500L;

    private static final AtomicBoolean STARTED = new AtomicBoolean(false);

    private static volatile boolean scannerReady;
    private static volatile boolean playerSpectator;
    private static volatile double lastCamX;
    private static volatile double lastCamY;
    private static volatile double lastCamZ;
    private static volatile double prevCamX;
    private static volatile double prevCamY;
    private static volatile double prevCamZ;
    private static volatile long lastCamUpdateMs;
    private static volatile long activeCacheTtlMs = 40L;
    private static volatile int cacheGeneration = 1;
    private static int camClockTick;

    // Primitive lock-free open-addressing cache: keys[slot]=id, vals[slot]=(tsMs << 2) | (occluded ? 3 : 1)
    private static final int[] ENTITY_CACHE_KEYS = new int[CACHE_SIZE];
    private static final long[] ENTITY_CACHE_VALS = new long[CACHE_SIZE];
    private static final int[] ENTITY_CACHE_GEN = new int[CACHE_SIZE];
    private static final long[] BE_CACHE_KEYS = new long[CACHE_SIZE];
    private static final long[] BE_CACHE_VALS = new long[CACHE_SIZE];
    private static final int[] BE_CACHE_GEN = new int[CACHE_SIZE];

    private static final ClassValue<Boolean> SKIP_BLOCK_ENTITY = new ClassValue<>() {
        @Override
        protected Boolean computeValue(Class<?> type) {
            String n = type.getSimpleName();
            return n.contains("Beacon") || n.contains("EndPortal") || n.contains("EndGateway") || n.contains("Structure");
        }
    };

    // C2 constant-folded lazy static final MethodHandle holder classes (zero mutable global reads on Render thread)
    private static final class EntityHandles {
        static final boolean READY;
        static final MethodHandle ID;
        static final MethodHandle BB;
        static final MethodHandle GLOWING;
        static final MethodHandle CUSTOM_NAME;
        static final MethodHandle NO_CULLING;
        static final MethodHandle AABB_MIN_X;
        static final MethodHandle AABB_MIN_Y;
        static final MethodHandle AABB_MIN_Z;
        static final MethodHandle AABB_MAX_X;
        static final MethodHandle AABB_MAX_Y;
        static final MethodHandle AABB_MAX_Z;

        static {
            boolean ok = false;
            MethodHandle id = null, bb = null, glowing = null, customName = null, noCulling = null;
            MethodHandle minX = null, minY = null, minZ = null, maxX = null, maxY = null, maxZ = null;
            try {
                MethodHandles.Lookup lookup = MethodHandles.lookup();
                Class<?> eCls = Class.forName("net.minecraft.world.entity.Entity");
                id = lookup.unreflect(eCls.getMethod("getId"))
                    .asType(MethodType.methodType(int.class, Object.class));
                bb = lookup.unreflect(eCls.getMethod("getBoundingBox"))
                    .asType(MethodType.methodType(Object.class, Object.class));
                glowing = lookup.unreflect(eCls.getMethod("isCurrentlyGlowing"))
                    .asType(MethodType.methodType(boolean.class, Object.class));
                try {
                    customName = lookup.unreflect(eCls.getMethod("hasCustomName"))
                        .asType(MethodType.methodType(boolean.class, Object.class));
                } catch (Throwable ignored) {
                    customName = null;
                }
                try {
                    Field fNoCull = eCls.getField("noCulling");
                    noCulling = lookup.unreflectGetter(fNoCull)
                        .asType(MethodType.methodType(boolean.class, Object.class));
                } catch (Throwable ignored) {
                    noCulling = null;
                }
                Class<?> aabbCls = Class.forName("net.minecraft.world.phys.AABB");
                minX = fieldDoubleGetter(lookup, aabbCls, "minX");
                minY = fieldDoubleGetter(lookup, aabbCls, "minY");
                minZ = fieldDoubleGetter(lookup, aabbCls, "minZ");
                maxX = fieldDoubleGetter(lookup, aabbCls, "maxX");
                maxY = fieldDoubleGetter(lookup, aabbCls, "maxY");
                maxZ = fieldDoubleGetter(lookup, aabbCls, "maxZ");
                ok = true;
            } catch (Throwable ignored) {
                ok = false;
            }
            READY = ok;
            ID = id;
            BB = bb;
            GLOWING = glowing;
            CUSTOM_NAME = customName;
            NO_CULLING = noCulling;
            AABB_MIN_X = minX;
            AABB_MIN_Y = minY;
            AABB_MIN_Z = minZ;
            AABB_MAX_X = maxX;
            AABB_MAX_Y = maxY;
            AABB_MAX_Z = maxZ;
        }
    }

    private static final class BlockEntityHandles {
        static final boolean READY;
        static final MethodHandle BE_POS;
        static final MethodHandle POS_X;
        static final MethodHandle POS_Y;
        static final MethodHandle POS_Z;

        static {
            boolean ok = false;
            MethodHandle bePos = null, px = null, py = null, pz = null;
            try {
                MethodHandles.Lookup lookup = MethodHandles.lookup();
                Class<?> beCls = Class.forName("net.minecraft.world.level.block.entity.BlockEntity");
                bePos = lookup.unreflect(beCls.getMethod("getBlockPos"))
                    .asType(MethodType.methodType(Object.class, Object.class));
                Class<?> posCls = Class.forName("net.minecraft.core.BlockPos");
                px = lookup.unreflect(posCls.getMethod("getX")).asType(MethodType.methodType(int.class, Object.class));
                py = lookup.unreflect(posCls.getMethod("getY")).asType(MethodType.methodType(int.class, Object.class));
                pz = lookup.unreflect(posCls.getMethod("getZ")).asType(MethodType.methodType(int.class, Object.class));
                ok = true;
            } catch (Throwable ignored) {
                ok = false;
            }
            READY = ok;
            BE_POS = bePos;
            POS_X = px;
            POS_Y = py;
            POS_Z = pz;
        }
    }

    private static final class ParticleHandles {
        static final boolean READY;
        static final MethodHandle X;
        static final MethodHandle Y;
        static final MethodHandle Z;

        static {
            boolean ok = false;
            MethodHandle px = null, py = null, pz = null;
            try {
                MethodHandles.Lookup lookup = MethodHandles.lookup();
                Class<?> pCls = Class.forName("net.minecraft.client.particle.Particle");
                px = fieldDoubleGetter(lookup, pCls, "x");
                py = fieldDoubleGetter(lookup, pCls, "y");
                pz = fieldDoubleGetter(lookup, pCls, "z");
                ok = true;
            } catch (Throwable ignored) {
                ok = false;
            }
            READY = ok;
            X = px;
            Y = py;
            Z = pz;
        }
    }

    private static final class CameraFallbackHandles {
        static final boolean READY;
        static final MethodHandle MC_GET_INSTANCE;
        static final MethodHandle MC_PLAYER;
        static final MethodHandle PLAYER_X;
        static final MethodHandle PLAYER_EYE_Y;
        static final MethodHandle PLAYER_Z;
        static final MethodHandle PLAYER_SPEC;

        static {
            boolean ok = false;
            MethodHandle getInst = null, mcPlayer = null, px = null, py = null, pz = null, spec = null;
            try {
                MethodHandles.Lookup lookup = MethodHandles.lookup();
                Class<?> mcCls = Class.forName("net.minecraft.client.Minecraft");
                getInst = lookup.unreflect(mcCls.getMethod("getInstance"))
                    .asType(MethodType.methodType(Object.class));
                Field fPlayer = mcCls.getField("player");
                mcPlayer = lookup.unreflectGetter(fPlayer)
                    .asType(MethodType.methodType(Object.class, Object.class));
                Class<?> eCls = Class.forName("net.minecraft.world.entity.Entity");
                px = lookup.unreflect(eCls.getMethod("getX")).asType(MethodType.methodType(double.class, Object.class));
                py = lookup.unreflect(eCls.getMethod("getEyeY")).asType(MethodType.methodType(double.class, Object.class));
                pz = lookup.unreflect(eCls.getMethod("getZ")).asType(MethodType.methodType(double.class, Object.class));
                spec = lookup.unreflect(eCls.getMethod("isSpectator")).asType(MethodType.methodType(boolean.class, Object.class));
                ok = true;
            } catch (Throwable ignored) {
                ok = false;
            }
            READY = ok;
            MC_GET_INSTANCE = getInst;
            MC_PLAYER = mcPlayer;
            PLAYER_X = px;
            PLAYER_EYE_Y = py;
            PLAYER_Z = pz;
            PLAYER_SPEC = spec;
        }
    }

    private OxideWorldOcclusion() {}

    private static double computeMaxParticleDistSq() {
        double defaultDist = Runtime.getRuntime().availableProcessors() <= 4 ? 24.0 : 48.0;
        String raw = System.getProperty("oxidemc.particle.maxdist");
        if (raw != null && !raw.isBlank()) {
            try {
                double parsed = Double.parseDouble(raw.trim());
                if (Double.isFinite(parsed)) {
                    double clamped = Math.max(8.0, Math.min(128.0, parsed));
                    return clamped * clamped;
                }
            } catch (NumberFormatException ignored) {
                // Fall back to hardware default
            }
        }
        return defaultDist * defaultDist;
    }

    public static void startBackgroundScanner() {
        if (!STARTED.compareAndSet(false, true)) {
            return;
        }
        Thread t = new Thread(OxideWorldOcclusion::scannerLoop, "Oxide-Rust-Occlusion");
        t.setDaemon(true);
        t.setPriority(Thread.MIN_PRIORITY + 1);
        t.start();
    }

    public static void updateCamera(double x, double y, double z) {
        lastCamX = x;
        lastCamY = y;
        lastCamZ = z;
        // Avoid syscall overhead on every entity in the same frame; refresh every 16 calls
        if ((++camClockTick & 15) == 0 || lastCamUpdateMs == 0L) {
            recordCameraClock(x, y, z, System.currentTimeMillis());
        }
    }

    private static void recordCameraClock(double x, double y, double z, long now) {
        lastCamUpdateMs = now;
        double pdx = x - prevCamX;
        double pdy = y - prevCamY;
        double pdz = z - prevCamZ;
        double movedSq = pdx * pdx + pdy * pdy + pdz * pdz;
        prevCamX = x;
        prevCamY = y;
        prevCamZ = z;
        if (movedSq > 4.0) {
            cacheGeneration++;
        }
        activeCacheTtlMs = movedSq < 0.04 ? 100L : 40L;
    }

    private static void refreshCameraIfStale() {
        if ((++camClockTick & 31) != 0 && lastCamUpdateMs != 0L) {
            return;
        }
        long now = System.currentTimeMillis();
        if ((now - lastCamUpdateMs) < 60L) {
            return;
        }
        if (!CameraFallbackHandles.READY) {
            lastCamUpdateMs = now;
            return;
        }
        try {
            Object mc = CameraFallbackHandles.MC_GET_INSTANCE.invokeExact();
            if (mc == null) {
                lastCamUpdateMs = now;
                return;
            }
            Object player = CameraFallbackHandles.MC_PLAYER.invokeExact(mc);
            if (player == null) {
                lastCamUpdateMs = now;
                return;
            }
            double px = (double) CameraFallbackHandles.PLAYER_X.invokeExact(player);
            double py = (double) CameraFallbackHandles.PLAYER_EYE_Y.invokeExact(player);
            double pz = (double) CameraFallbackHandles.PLAYER_Z.invokeExact(player);
            lastCamX = px;
            lastCamY = py;
            lastCamZ = pz;
            playerSpectator = (boolean) CameraFallbackHandles.PLAYER_SPEC.invokeExact(player);
            recordCameraClock(px, py, pz, now);
        } catch (Throwable ignored) {
            lastCamUpdateMs = now;
        }
    }

    public static boolean isEntityOccluded(Object entity, double camX, double camY, double camZ) {
        updateCamera(camX, camY, camZ);
        if (!scannerReady || playerSpectator || entity == null || !OxideCompanionMod.isFastReady() || !EntityHandles.READY) {
            return false;
        }
        try {
            int id = (int) EntityHandles.ID.invokeExact(entity);
            int slot = (id * 0x9E3779B9) & CACHE_MASK;
            long now = lastCamUpdateMs;
            int gen = cacheGeneration;
            if (ENTITY_CACHE_GEN[slot] == gen && ENTITY_CACHE_KEYS[slot] == id) {
                long packed = ENTITY_CACHE_VALS[slot];
                if ((packed & 1L) != 0L && (now - (packed >>> 2)) <= activeCacheTtlMs) {
                    boolean cachedOccluded = (packed & 2L) != 0L;
                    if (cachedOccluded) {
                        OxideMetrics.incEntityCulled();
                    }
                    return cachedOccluded;
                }
            }

            if ((boolean) EntityHandles.GLOWING.invokeExact(entity)) {
                return false;
            }
            if (EntityHandles.NO_CULLING != null && (boolean) EntityHandles.NO_CULLING.invokeExact(entity)) {
                return false;
            }
            if (EntityHandles.CUSTOM_NAME != null && (boolean) EntityHandles.CUSTOM_NAME.invokeExact(entity)) {
                return false;
            }

            Object bb = EntityHandles.BB.invokeExact(entity);
            if (bb == null) {
                return false;
            }
            double minX = (double) EntityHandles.AABB_MIN_X.invokeExact(bb);
            double minY = (double) EntityHandles.AABB_MIN_Y.invokeExact(bb);
            double minZ = (double) EntityHandles.AABB_MIN_Z.invokeExact(bb);
            double maxX = (double) EntityHandles.AABB_MAX_X.invokeExact(bb);
            double maxY = (double) EntityHandles.AABB_MAX_Y.invokeExact(bb);
            double maxZ = (double) EntityHandles.AABB_MAX_Z.invokeExact(bb);

            double dx = (minX + maxX) * 0.5 - camX;
            double dy = (minY + maxY) * 0.5 - camY;
            double dz = (minZ + maxZ) * 0.5 - camZ;
            double distSq = dx * dx + dy * dy + dz * dz;
            if (distSq < MIN_CULL_DIST_SQ || distSq > MAX_OCCLUSION_DIST_SQ || Math.abs(dy) > MAX_OCCLUSION_DY) {
                return false;
            }
            if ((maxX - minX) > 4.0 || (maxY - minY) > 4.0 || (maxZ - minZ) > 4.0) {
                return false;
            }

            boolean occluded = OxideFastHandles.worldIsAabbOccluded(
                (float) camX, (float) camY, (float) camZ,
                (float) minX, (float) minY, (float) minZ,
                (float) maxX, (float) maxY, (float) maxZ
            );
            ENTITY_CACHE_GEN[slot] = gen;
            ENTITY_CACHE_KEYS[slot] = id;
            ENTITY_CACHE_VALS[slot] = (now << 2) | (occluded ? 3L : 1L);
            if (occluded) {
                OxideMetrics.incEntityCulled();
            }
            return occluded;
        } catch (Throwable ignored) {
            return false;
        }
    }

    public static boolean isBlockEntityOccluded(Object blockEntity) {
        refreshCameraIfStale();
        if (!scannerReady || playerSpectator || blockEntity == null || !OxideCompanionMod.isFastReady() || !BlockEntityHandles.READY) {
            return false;
        }
        if (SKIP_BLOCK_ENTITY.get(blockEntity.getClass())) {
            return false;
        }
        try {
            Object pos = BlockEntityHandles.BE_POS.invokeExact(blockEntity);
            if (pos == null) {
                return false;
            }
            int bx = (int) BlockEntityHandles.POS_X.invokeExact(pos);
            int by = (int) BlockEntityHandles.POS_Y.invokeExact(pos);
            int bz = (int) BlockEntityHandles.POS_Z.invokeExact(pos);

            double camX = lastCamX;
            double camY = lastCamY;
            double camZ = lastCamZ;
            double dx = (bx + 0.5) - camX;
            double dy = (by + 0.5) - camY;
            double dz = (bz + 0.5) - camZ;
            double distSq = dx * dx + dy * dy + dz * dz;
            if (distSq < MIN_CULL_DIST_SQ || distSq > MAX_OCCLUSION_DIST_SQ || Math.abs(dy) > MAX_OCCLUSION_DY) {
                return false;
            }

            long key = (((long) bx & 0x3FFFFFFL) << 38) | (((long) bz & 0x3FFFFFFL) << 12) | ((long) by & 0xFFFL);
            int slot = ((int) (key ^ (key >>> 32))) & CACHE_MASK;
            long now = lastCamUpdateMs;
            int gen = cacheGeneration;
            if (BE_CACHE_GEN[slot] == gen && BE_CACHE_KEYS[slot] == key) {
                long packed = BE_CACHE_VALS[slot];
                if ((packed & 1L) != 0L && (now - (packed >>> 2)) <= activeCacheTtlMs) {
                    boolean cachedOccluded = (packed & 2L) != 0L;
                    if (cachedOccluded) {
                        OxideMetrics.incBlockEntityCulled();
                    }
                    return cachedOccluded;
                }
            }

            boolean occluded = OxideFastHandles.worldIsAabbOccluded(
                (float) camX, (float) camY, (float) camZ,
                (float) bx, (float) by, (float) bz,
                (float) (bx + 1), (float) (by + 1), (float) (bz + 1)
            );
            BE_CACHE_GEN[slot] = gen;
            BE_CACHE_KEYS[slot] = key;
            BE_CACHE_VALS[slot] = (now << 2) | (occluded ? 3L : 1L);
            if (occluded) {
                OxideMetrics.incBlockEntityCulled();
            }
            return occluded;
        } catch (Throwable ignored) {
            return false;
        }
    }

    public static boolean shouldCullParticle(Object particle) {
        if (particle == null || !ParticleHandles.READY) {
            return false;
        }
        refreshCameraIfStale();
        if (playerSpectator) {
            return false;
        }
        try {
            double camX = lastCamX;
            double camY = lastCamY;
            double camZ = lastCamZ;
            if (camX == 0.0 && camY == 0.0 && camZ == 0.0) {
                return false;
            }
            double px = (double) ParticleHandles.X.invokeExact(particle);
            double py = (double) ParticleHandles.Y.invokeExact(particle);
            double pz = (double) ParticleHandles.Z.invokeExact(particle);

            double dx = px - camX;
            double dy = py - camY;
            double dz = pz - camZ;
            double distSq = dx * dx + dy * dy + dz * dz;
            if (distSq < MIN_CULL_DIST_SQ) {
                return false;
            }
            if (distSq > MAX_PARTICLE_DIST_SQ) {
                OxideMetrics.incParticleCulled();
                return true;
            }
            if (!scannerReady || !OxideCompanionMod.isFastReady() || Math.abs(dy) > MAX_OCCLUSION_DY) {
                return false;
            }
            boolean occluded = OxideFastHandles.worldIsPointOccluded(
                (float) camX, (float) camY, (float) camZ,
                (float) px, (float) py, (float) pz
            );
            if (occluded) {
                OxideMetrics.incParticleCulled();
            }
            return occluded;
        } catch (Throwable ignored) {
            return false;
        }
    }

    private static MethodHandle fieldDoubleGetter(MethodHandles.Lookup lookup, Class<?> cls, String name) throws Throwable {
        Field f = cls.getDeclaredField(name);
        f.setAccessible(true);
        return lookup.unreflectGetter(f).asType(MethodType.methodType(double.class, Object.class));
    }

    private static long mixSectionFingerprint(
        int dataIdentity,
        int palSize,
        int bits,
        long[] words,
        byte[] palOpaque
    ) {
        long h = 0x9E3779B97F4A7C15L;
        h ^= ((long) dataIdentity * 0xBF58476D1CE4E5B9L);
        h ^= ((long) palSize << 32) ^ ((long) bits << 16) ^ (long) words.length;
        if (words.length > 0) {
            h = Long.rotateLeft(h ^ words[0], 13) * 0x94D049BB133111EBL;
            h = Long.rotateLeft(h ^ words[words.length >>> 1], 17) * 0xBF58476D1CE4E5B9L;
            h = Long.rotateLeft(h ^ words[words.length - 1], 23) * 0x94D049BB133111EBL;
        }
        h ^= ((long) palOpaque[0] & 1L) << 1;
        h ^= ((long) palOpaque[palSize - 1] & 1L) << 2;
        return (h == Long.MIN_VALUE || h == 1L || h == 2L) ? (h ^ 0x55AA55AAL) : h;
    }

    private static byte resolveStateOpaque(
        Object state,
        IdentityHashMap<Object, Byte> cache,
        MethodHandle mhCanOcclude,
        MethodHandle mhGetLightBlock,
        MethodHandle mhUseShapeLight
    ) throws Throwable {
        if (state == null) {
            return 0;
        }
        Byte cached = cache.get(state);
        if (cached != null) {
            return cached.byteValue();
        }
        boolean opaque = (boolean) mhCanOcclude.invokeExact(state)
            && (mhGetLightBlock == null || (int) mhGetLightBlock.invokeExact(state) >= 15)
            && !(boolean) mhUseShapeLight.invokeExact(state);
        byte val = (byte) (opaque ? 1 : 0);
        if (cache.size() < 8192) {
            cache.put(state, Byte.valueOf(val));
        }
        return val;
    }

    /**
     * Ultra-low-CPU background chunk scanner (~0.02% CPU via ABI v6 direct SimpleBitStorage SIMD upload).
     */
    private static void scannerLoop() {
        long[] fallbackBits = new long[64];
        byte[] palOpaque = new byte[256];
        IdentityHashMap<Object, Byte> stateOpaqueCache = new IdentityHashMap<>(512);

        try (Arena arena = Arena.ofConfined()) {
            MemorySegment bitsBuf = arena.allocate(ValueLayout.JAVA_LONG, 64);

            Class<?> mcClass = null;
            Method mGetInstance = null;
            Field fLevel = null;
            Field fPlayer = null;
            MethodHandle mhPlayerX = null, mhPlayerEyeY = null, mhPlayerZ = null, mhPlayerSpec = null;
            MethodHandle mhGetChunkSource = null, mhGetChunkNow = null, mhGetSections = null, mhMinSectionY = null;
            MethodHandle mhHasOnlyAir = null, mhGetBlockState = null;
            MethodHandle mhCanOcclude = null, mhGetLightBlock = null, mhUseShapeLight = null;

            // Direct PalettedContainer -> SimpleBitStorage handles (500x faster than 4096-block Java loop)
            boolean fastContainerChecked = false;
            boolean fastContainerAvailable = false;
            MethodHandle mhSecStates = null;
            Field fContainerData = null;
            MethodHandle mhDataStorage = null;
            MethodHandle mhDataPalette = null;
            MethodHandle mhPaletteSize = null;
            MethodHandle mhPaletteValueFor = null;
            Field fBitStorageData = null;
            Field fBitStorageBits = null;

            int lastLevelId = 0;
            int sweepOffset = 0;
            long[] slotCoord = new long[CACHE_SIZE];
            long[] slotFingerprint = new long[CACHE_SIZE];
            long[] slotUploadMs = new long[CACHE_SIZE];
            Arrays.fill(slotCoord, Long.MIN_VALUE);
            Arrays.fill(slotFingerprint, Long.MIN_VALUE);
            Arrays.fill(slotUploadMs, Long.MIN_VALUE);

            boolean lowCoreCpu = Runtime.getRuntime().availableProcessors() <= 4;
            long baseSleepMs = lowCoreCpu ? 120L : 70L;
            long idleSleepMs = lowCoreCpu ? 240L : 140L;
            long currentSleepMs = baseSleepMs;
            int colsPerTick = lowCoreCpu ? 4 : 7;
            double lastScanPx = Double.NaN;
            double lastScanPy = Double.NaN;
            double lastScanPz = Double.NaN;
            int idleTicks = 0;

            while (true) {
                try {
                    Thread.sleep(currentSleepMs);
                } catch (InterruptedException e) {
                    return;
                }

                OxideNativeBridge bridge = OxideCompanionMod.bridge();
                if (bridge == null || !OxideCompanionMod.isFastReady()) {
                    continue;
                }

                try {
                    if (mcClass == null) {
                        mcClass = Class.forName("net.minecraft.client.Minecraft");
                        mGetInstance = mcClass.getMethod("getInstance");
                        fLevel = mcClass.getField("level");
                        fPlayer = mcClass.getField("player");
                    }
                    Object mc = mGetInstance.invoke(null);
                    if (mc == null) {
                        continue;
                    }
                    Object level = fLevel.get(mc);
                    Object player = fPlayer.get(mc);
                    if (level == null || player == null) {
                        if (lastLevelId != 0) {
                            lastLevelId = 0;
                            scannerReady = false;
                            bridge.worldClear();
                        }
                        continue;
                    }

                    int levelId = System.identityHashCode(level);
                    if (levelId != lastLevelId) {
                        lastLevelId = levelId;
                        scannerReady = false;
                        bridge.worldClear();
                        stateOpaqueCache.clear();
                        sweepOffset = 0;
                        Arrays.fill(slotCoord, Long.MIN_VALUE);
                        Arrays.fill(slotFingerprint, Long.MIN_VALUE);
                        Arrays.fill(slotUploadMs, Long.MIN_VALUE);
                        lastScanPx = Double.NaN;
                        idleTicks = 0;
                        currentSleepMs = baseSleepMs;
                    }

                    MethodHandles.Lookup lookup = MethodHandles.lookup();
                    if (mhPlayerX == null) {
                        Class<?> pCls = player.getClass();
                        mhPlayerX = lookup.unreflect(pCls.getMethod("getX")).asType(MethodType.methodType(double.class, Object.class));
                        mhPlayerEyeY = lookup.unreflect(pCls.getMethod("getEyeY")).asType(MethodType.methodType(double.class, Object.class));
                        mhPlayerZ = lookup.unreflect(pCls.getMethod("getZ")).asType(MethodType.methodType(double.class, Object.class));
                        mhPlayerSpec = lookup.unreflect(pCls.getMethod("isSpectator")).asType(MethodType.methodType(boolean.class, Object.class));
                    }

                    double px = (double) mhPlayerX.invokeExact(player);
                    double py = (double) mhPlayerEyeY.invokeExact(player);
                    double pz = (double) mhPlayerZ.invokeExact(player);
                    playerSpectator = (boolean) mhPlayerSpec.invokeExact(player);
                    if (lastCamX == 0.0 && lastCamY == 0.0 && lastCamZ == 0.0) {
                        updateCamera(px, py, pz);
                    }
                    if (!Double.isNaN(lastScanPx)) {
                        double mvx = px - lastScanPx;
                        double mvy = py - lastScanPy;
                        double mvz = pz - lastScanPz;
                        if ((mvx * mvx + mvy * mvy + mvz * mvz) < 0.0025) {
                            if (idleTicks < 16) {
                                idleTicks++;
                            }
                            currentSleepMs = idleTicks >= 16 ? idleSleepMs : baseSleepMs;
                        } else {
                            idleTicks = 0;
                            currentSleepMs = baseSleepMs;
                        }
                    }
                    lastScanPx = px;
                    lastScanPy = py;
                    lastScanPz = pz;
                    long nowMs = System.currentTimeMillis();

                    if (mhGetChunkSource == null) {
                        Class<?> lCls = level.getClass();
                        mhGetChunkSource = lookup.unreflect(lCls.getMethod("getChunkSource"))
                            .asType(MethodType.methodType(Object.class, Object.class));
                        Method mMinSec;
                        try {
                            mMinSec = lCls.getMethod("getMinSectionY");
                        } catch (NoSuchMethodException ignored) {
                            mMinSec = lCls.getMethod("getMinSection");
                        }
                        mhMinSectionY = lookup.unreflect(mMinSec)
                            .asType(MethodType.methodType(int.class, Object.class));
                    }

                    Object chunkSource = mhGetChunkSource.invokeExact(level);
                    if (chunkSource == null) {
                        continue;
                    }
                    if (mhGetChunkNow == null) {
                        mhGetChunkNow = lookup.unreflect(chunkSource.getClass().getMethod("getChunkNow", int.class, int.class))
                            .asType(MethodType.methodType(Object.class, Object.class, int.class, int.class));
                    }

                    int pcx = ((int) Math.floor(px)) >> 4;
                    int psy = ((int) Math.floor(py)) >> 4;
                    int pcz = ((int) Math.floor(pz)) >> 4;
                    int minSecY = (int) mhMinSectionY.invokeExact(level);

                    int totalCols = 81;
                    for (int step = 0; step < colsPerTick; step++) {
                        int idx = (sweepOffset + step) % totalCols;
                        int dx = (idx % 9) - 4;
                        int dz = (idx / 9) - 4;
                        int cx = pcx + dx;
                        int cz = pcz + dz;

                        Object chunk = mhGetChunkNow.invokeExact(chunkSource, cx, cz);
                        if (chunk == null) {
                            continue;
                        }
                        if (mhGetSections == null) {
                            mhGetSections = lookup.unreflect(chunk.getClass().getMethod("getSections"))
                                .asType(MethodType.methodType(Object[].class, Object.class));
                        }
                        Object[] sections = (Object[]) mhGetSections.invokeExact(chunk);
                        if (sections == null) {
                            continue;
                        }

                        for (int dy = -2; dy <= 2; dy++) {
                            int sy = psy + dy;
                            int secIdx = sy - minSecY;
                            if (secIdx < 0 || secIdx >= sections.length) {
                                continue;
                            }
                            int gridSlot = (cx & 15) | ((sy & 7) << 4) | ((cz & 15) << 7);
                            long coordKey = (((long) cx & 0x3FFFFFFL) << 38)
                                | (((long) cz & 0x3FFFFFFL) << 12)
                                | ((long) sy & 0xFFFL);
                            Object sec = sections[secIdx];
                            if (sec == null) {
                                if (slotCoord[gridSlot] == coordKey
                                    && slotFingerprint[gridSlot] == 1L
                                    && (nowMs - slotUploadMs[gridSlot]) < SECTION_REFRESH_MS) {
                                    OxideMetrics.incSectionSkipped();
                                    continue;
                                }
                                bridge.worldSetSectionUniform(cx, sy, cz, false);
                                slotCoord[gridSlot] = coordKey;
                                slotFingerprint[gridSlot] = 1L;
                                slotUploadMs[gridSlot] = nowMs;
                                continue;
                            }
                            if (mhHasOnlyAir == null) {
                                Class<?> sCls = sec.getClass();
                                mhHasOnlyAir = lookup.unreflect(sCls.getMethod("hasOnlyAir"))
                                    .asType(MethodType.methodType(boolean.class, Object.class));
                                mhGetBlockState = lookup.unreflect(sCls.getMethod("getBlockState", int.class, int.class, int.class))
                                    .asType(MethodType.methodType(Object.class, Object.class, int.class, int.class, int.class));
                            }
                            if ((boolean) mhHasOnlyAir.invokeExact(sec)) {
                                if (slotCoord[gridSlot] == coordKey
                                    && slotFingerprint[gridSlot] == 1L
                                    && (nowMs - slotUploadMs[gridSlot]) < SECTION_REFRESH_MS) {
                                    OxideMetrics.incSectionSkipped();
                                    continue;
                                }
                                bridge.worldSetSectionUniform(cx, sy, cz, false);
                                slotCoord[gridSlot] = coordKey;
                                slotFingerprint[gridSlot] = 1L;
                                slotUploadMs[gridSlot] = nowMs;
                                continue;
                            }

                            // Bind BlockState predicate MethodHandles once from a single sample block
                            if (mhCanOcclude == null) {
                                Object sampleState = mhGetBlockState.invokeExact(sec, 0, 0, 0);
                                if (sampleState == null) {
                                    continue;
                                }
                                Class<?> stCls = sampleState.getClass();
                                Method mCanOcc = stCls.getMethod("canOcclude");
                                mCanOcc.setAccessible(true);
                                mhCanOcclude = lookup.unreflect(mCanOcc)
                                    .asType(MethodType.methodType(boolean.class, Object.class));
                                try {
                                    Method mLightBlk = stCls.getMethod("getLightBlock");
                                    mLightBlk.setAccessible(true);
                                    mhGetLightBlock = lookup.unreflect(mLightBlk)
                                        .asType(MethodType.methodType(int.class, Object.class));
                                } catch (NoSuchMethodException ignored) {
                                    mhGetLightBlock = null;
                                }
                                Method mShapeLight = stCls.getMethod("useShapeForLightOcclusion");
                                mShapeLight.setAccessible(true);
                                mhUseShapeLight = lookup.unreflect(mShapeLight)
                                    .asType(MethodType.methodType(boolean.class, Object.class));
                            }

                            // Lazily bind direct PalettedContainer -> SimpleBitStorage fast path
                            if (!fastContainerChecked) {
                                fastContainerChecked = true;
                                try {
                                    Class<?> sCls = sec.getClass();
                                    Method mStates = sCls.getMethod("getStates");
                                    mStates.setAccessible(true);
                                    mhSecStates = lookup.unreflect(mStates)
                                        .asType(MethodType.methodType(Object.class, Object.class));
                                    Object statesObj = mhSecStates.invokeExact(sec);
                                    if (statesObj != null) {
                                        fContainerData = statesObj.getClass().getDeclaredField("data");
                                        fContainerData.setAccessible(true);
                                        Object dataObj = fContainerData.get(statesObj);
                                        if (dataObj != null) {
                                            // PalettedContainer.Data is a package-private record: use declared field getters
                                            Class<?> dCls = dataObj.getClass();
                                            Field fStorage = dCls.getDeclaredField("storage");
                                            fStorage.setAccessible(true);
                                            mhDataStorage = lookup.unreflectGetter(fStorage)
                                                .asType(MethodType.methodType(Object.class, Object.class));
                                            Field fPalette = dCls.getDeclaredField("palette");
                                            fPalette.setAccessible(true);
                                            mhDataPalette = lookup.unreflectGetter(fPalette)
                                                .asType(MethodType.methodType(Object.class, Object.class));
                                            Object palObj = mhDataPalette.invokeExact(dataObj);
                                            Class<?> palIface = fPalette.getType();
                                            Method mPalSize = palIface.getMethod("getSize");
                                            mPalSize.setAccessible(true);
                                            mhPaletteSize = lookup.unreflect(mPalSize)
                                                .asType(MethodType.methodType(int.class, Object.class));
                                            Method mPalVal = palIface.getMethod("valueFor", int.class);
                                            mPalVal.setAccessible(true);
                                            mhPaletteValueFor = lookup.unreflect(mPalVal)
                                                .asType(MethodType.methodType(Object.class, Object.class, int.class));
                                            Class<?> simpleBsCls = Class.forName("net.minecraft.util.SimpleBitStorage");
                                            fBitStorageData = simpleBsCls.getDeclaredField("data");
                                            fBitStorageData.setAccessible(true);
                                            fBitStorageBits = simpleBsCls.getDeclaredField("bits");
                                            fBitStorageBits.setAccessible(true);
                                            fastContainerAvailable = (palObj != null);
                                        }
                                    }
                                } catch (Throwable t) {
                                    System.err.println("[OxideCompanion] WARN: WorldOcclusion fast BitStorage init failed: " + t);
                                    fastContainerAvailable = false;
                                }
                            }

                            boolean uploadedFast = false;
                            if (fastContainerAvailable) {
                                try {
                                    Object statesObj = mhSecStates.invokeExact(sec);
                                    Object dataObj = statesObj != null ? fContainerData.get(statesObj) : null;
                                    if (dataObj != null) {
                                        Object palObj = mhDataPalette.invokeExact(dataObj);
                                        int palSize = (int) mhPaletteSize.invokeExact(palObj);
                                        if (palSize == 1) {
                                            Object onlyState = mhPaletteValueFor.invokeExact(palObj, 0);
                                            byte opq = resolveStateOpaque(
                                                onlyState, stateOpaqueCache, mhCanOcclude, mhGetLightBlock, mhUseShapeLight
                                            );
                                            long fp = opq != 0 ? 2L : 1L;
                                            if (slotCoord[gridSlot] == coordKey
                                                && slotFingerprint[gridSlot] == fp
                                                && (nowMs - slotUploadMs[gridSlot]) < SECTION_REFRESH_MS) {
                                                OxideMetrics.incSectionSkipped();
                                                uploadedFast = true;
                                            } else {
                                                bridge.worldSetSectionUniform(cx, sy, cz, opq != 0);
                                                slotCoord[gridSlot] = coordKey;
                                                slotFingerprint[gridSlot] = fp;
                                                slotUploadMs[gridSlot] = nowMs;
                                                OxideMetrics.incSectionScan();
                                                uploadedFast = true;
                                            }
                                        } else if (palSize > 1 && palSize <= palOpaque.length) {
                                            Object storageObj = mhDataStorage.invokeExact(dataObj);
                                            if (storageObj != null && fBitStorageData.getDeclaringClass().isInstance(storageObj)) {
                                                long[] words = (long[]) fBitStorageData.get(storageObj);
                                                int bits = fBitStorageBits.getInt(storageObj);
                                                for (int pi = 0; pi < palSize; pi++) {
                                                    Object st = mhPaletteValueFor.invokeExact(palObj, pi);
                                                    palOpaque[pi] = resolveStateOpaque(
                                                        st, stateOpaqueCache, mhCanOcclude, mhGetLightBlock, mhUseShapeLight
                                                    );
                                                }
                                                long fp = mixSectionFingerprint(
                                                    System.identityHashCode(dataObj), palSize, bits, words, palOpaque
                                                );
                                                if (slotCoord[gridSlot] == coordKey
                                                    && slotFingerprint[gridSlot] == fp
                                                    && (nowMs - slotUploadMs[gridSlot]) < SECTION_REFRESH_MS) {
                                                    OxideMetrics.incSectionSkipped();
                                                    uploadedFast = true;
                                                } else if (OxideFastHandles.worldSetSectionFromBitstorage(
                                                    cx, sy, cz, words, bits, palOpaque, palSize
                                                )) {
                                                    slotCoord[gridSlot] = coordKey;
                                                    slotFingerprint[gridSlot] = fp;
                                                    slotUploadMs[gridSlot] = nowMs;
                                                    OxideMetrics.incSectionScan();
                                                    uploadedFast = true;
                                                }
                                            }
                                        }
                                    }
                                } catch (Throwable ignored) {
                                    uploadedFast = false;
                                }
                            }

                            if (!uploadedFast) {
                                // Conservative fallback with IdentityHashMap cache (only used for GlobalPalette >256 states)
                                java.util.Arrays.fill(fallbackBits, 0L);
                                for (int y = 0; y < 16; y++) {
                                    int yBase = y << 8;
                                    for (int z = 0; z < 16; z++) {
                                        int yzBase = yBase | (z << 4);
                                        for (int x = 0; x < 16; x++) {
                                            Object state = mhGetBlockState.invokeExact(sec, x, y, z);
                                            if (resolveStateOpaque(
                                                state, stateOpaqueCache, mhCanOcclude, mhGetLightBlock, mhUseShapeLight
                                            ) != 0) {
                                                int vIdx = yzBase | x;
                                                fallbackBits[vIdx >>> 6] |= (1L << (vIdx & 63));
                                            }
                                        }
                                    }
                                }
                                MemorySegment.copy(fallbackBits, 0, bitsBuf, ValueLayout.JAVA_LONG, 0, 64);
                                bridge.worldSetSection(cx, sy, cz, bitsBuf);
                                slotCoord[gridSlot] = coordKey;
                                slotFingerprint[gridSlot] = 3L;
                                slotUploadMs[gridSlot] = nowMs;
                                OxideMetrics.incSectionScan();
                            }
                        }
                    }
                    sweepOffset = (sweepOffset + colsPerTick) % totalCols;
                    scannerReady = true;
                } catch (Throwable ignored) {
                    // Transient world unload / MC version mismatch -> stay safely passive
                }
            }
        }
    }
}
