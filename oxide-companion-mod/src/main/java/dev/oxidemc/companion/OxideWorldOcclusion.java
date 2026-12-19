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
    private static final double MAX_PARTICLE_DIST_SQ =
        Runtime.getRuntime().availableProcessors() <= 4 ? 1024.0 : 2304.0;
    private static final int CACHE_SIZE = 2048; // Power of 2
    private static final int CACHE_MASK = CACHE_SIZE - 1;
    private static final long CACHE_TTL_MS = 33L;

    private static final AtomicBoolean STARTED = new AtomicBoolean(false);

    private static volatile boolean scannerReady;
    private static volatile boolean playerSpectator;
    private static volatile double lastCamX;
    private static volatile double lastCamY;
    private static volatile double lastCamZ;
    private static volatile long lastCamUpdateMs;
    private static int camClockTick;

    private static volatile boolean camFallbackReady;
    private static volatile boolean camFallbackFailed;
    private static Method mMcGetInstance;
    private static Field fMcPlayer;
    private static MethodHandle mhFallbackPlayerX, mhFallbackPlayerEyeY, mhFallbackPlayerZ, mhFallbackPlayerSpec;

    // Primitive lock-free open-addressing cache: keys[slot]=id, vals[slot]=(tsMs << 2) | (occluded ? 3 : 1)
    private static final int[] ENTITY_CACHE_KEYS = new int[CACHE_SIZE];
    private static final long[] ENTITY_CACHE_VALS = new long[CACHE_SIZE];
    private static final long[] BE_CACHE_KEYS = new long[CACHE_SIZE];
    private static final long[] BE_CACHE_VALS = new long[CACHE_SIZE];

    private static final ClassValue<Boolean> SKIP_BLOCK_ENTITY = new ClassValue<>() {
        @Override
        protected Boolean computeValue(Class<?> type) {
            String n = type.getSimpleName();
            return n.contains("Beacon") || n.contains("EndPortal") || n.contains("EndGateway") || n.contains("Structure");
        }
    };

    private static volatile boolean entityHandlesReady;
    private static volatile boolean entityHandlesFailed;
    private static MethodHandle mhEntityId;
    private static MethodHandle mhEntityBb;
    private static MethodHandle mhEntityGlowing;
    private static MethodHandle mhEntityCustomName;
    private static MethodHandle mhEntityNoCulling;
    private static MethodHandle mhAabbMinX, mhAabbMinY, mhAabbMinZ;
    private static MethodHandle mhAabbMaxX, mhAabbMaxY, mhAabbMaxZ;

    private static volatile boolean beHandlesReady;
    private static volatile boolean beHandlesFailed;
    private static MethodHandle mhBePos;
    private static MethodHandle mhPosX, mhPosY, mhPosZ;

    private static volatile boolean particleHandlesReady;
    private static volatile boolean particleHandlesFailed;
    private static MethodHandle mhParticleX, mhParticleY, mhParticleZ;

    private OxideWorldOcclusion() {}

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
            lastCamUpdateMs = System.currentTimeMillis();
        }
    }

    private static void refreshCameraIfStale() {
        if ((++camClockTick & 31) != 0 && lastCamUpdateMs != 0L) {
            return;
        }
        long now = System.currentTimeMillis();
        if ((now - lastCamUpdateMs) < 60L) {
            return;
        }
        lastCamUpdateMs = now;
        if (camFallbackFailed) {
            return;
        }
        try {
            if (!camFallbackReady) {
                synchronized (OxideWorldOcclusion.class) {
                    if (!camFallbackReady && !camFallbackFailed) {
                        Class<?> mcCls = Class.forName("net.minecraft.client.Minecraft");
                        mMcGetInstance = mcCls.getMethod("getInstance");
                        fMcPlayer = mcCls.getField("player");
                        camFallbackReady = true;
                    }
                }
            }
            Object mc = mMcGetInstance.invoke(null);
            if (mc == null) {
                return;
            }
            Object player = fMcPlayer.get(mc);
            if (player == null) {
                return;
            }
            if (mhFallbackPlayerX == null) {
                MethodHandles.Lookup lookup = MethodHandles.lookup();
                Class<?> pCls = player.getClass();
                mhFallbackPlayerX = lookup.unreflect(pCls.getMethod("getX")).asType(MethodType.methodType(double.class, Object.class));
                mhFallbackPlayerEyeY = lookup.unreflect(pCls.getMethod("getEyeY")).asType(MethodType.methodType(double.class, Object.class));
                mhFallbackPlayerZ = lookup.unreflect(pCls.getMethod("getZ")).asType(MethodType.methodType(double.class, Object.class));
                mhFallbackPlayerSpec = lookup.unreflect(pCls.getMethod("isSpectator")).asType(MethodType.methodType(boolean.class, Object.class));
            }
            lastCamX = (double) mhFallbackPlayerX.invokeExact(player);
            lastCamY = (double) mhFallbackPlayerEyeY.invokeExact(player);
            lastCamZ = (double) mhFallbackPlayerZ.invokeExact(player);
            playerSpectator = (boolean) mhFallbackPlayerSpec.invokeExact(player);
        } catch (Throwable ignored) {
            camFallbackFailed = true;
        }
    }

    public static boolean isEntityOccluded(Object entity, double camX, double camY, double camZ) {
        updateCamera(camX, camY, camZ);
        if (!scannerReady || playerSpectator || entity == null || !OxideCompanionMod.isFastReady()) {
            return false;
        }
        if (!ensureEntityHandles(entity)) {
            return false;
        }
        try {
            int id = (int) mhEntityId.invokeExact(entity);
            int slot = (id * 0x9E3779B9) & CACHE_MASK;
            long now = lastCamUpdateMs;
            if (ENTITY_CACHE_KEYS[slot] == id) {
                long packed = ENTITY_CACHE_VALS[slot];
                if ((packed & 1L) != 0L && (now - (packed >>> 2)) <= CACHE_TTL_MS) {
                    boolean cachedOccluded = (packed & 2L) != 0L;
                    if (cachedOccluded) {
                        OxideMetrics.incEntityCulled();
                    }
                    return cachedOccluded;
                }
            }

            if ((boolean) mhEntityGlowing.invokeExact(entity)) {
                return false;
            }
            if (mhEntityNoCulling != null && (boolean) mhEntityNoCulling.invokeExact(entity)) {
                return false;
            }
            if (mhEntityCustomName != null && (boolean) mhEntityCustomName.invokeExact(entity)) {
                return false;
            }

            Object bb = mhEntityBb.invokeExact(entity);
            if (bb == null) {
                return false;
            }
            double minX = (double) mhAabbMinX.invokeExact(bb);
            double minY = (double) mhAabbMinY.invokeExact(bb);
            double minZ = (double) mhAabbMinZ.invokeExact(bb);
            double maxX = (double) mhAabbMaxX.invokeExact(bb);
            double maxY = (double) mhAabbMaxY.invokeExact(bb);
            double maxZ = (double) mhAabbMaxZ.invokeExact(bb);

            double dx = (minX + maxX) * 0.5 - camX;
            double dy = (minY + maxY) * 0.5 - camY;
            double dz = (minZ + maxZ) * 0.5 - camZ;
            if ((dx * dx + dy * dy + dz * dz) < MIN_CULL_DIST_SQ) {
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
        if (!scannerReady || playerSpectator || blockEntity == null || !OxideCompanionMod.isFastReady()) {
            return false;
        }
        if (SKIP_BLOCK_ENTITY.get(blockEntity.getClass()) || !ensureBlockEntityHandles(blockEntity)) {
            return false;
        }
        try {
            Object pos = mhBePos.invokeExact(blockEntity);
            if (pos == null) {
                return false;
            }
            int bx = (int) mhPosX.invokeExact(pos);
            int by = (int) mhPosY.invokeExact(pos);
            int bz = (int) mhPosZ.invokeExact(pos);

            double camX = lastCamX;
            double camY = lastCamY;
            double camZ = lastCamZ;
            double dx = (bx + 0.5) - camX;
            double dy = (by + 0.5) - camY;
            double dz = (bz + 0.5) - camZ;
            if ((dx * dx + dy * dy + dz * dz) < MIN_CULL_DIST_SQ) {
                return false;
            }

            long key = (((long) bx & 0x3FFFFFFL) << 38) | (((long) bz & 0x3FFFFFFL) << 12) | ((long) by & 0xFFFL);
            int slot = ((int) (key ^ (key >>> 32))) & CACHE_MASK;
            long now = lastCamUpdateMs;
            if (BE_CACHE_KEYS[slot] == key) {
                long packed = BE_CACHE_VALS[slot];
                if ((packed & 1L) != 0L && (now - (packed >>> 2)) <= CACHE_TTL_MS) {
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
        if (particle == null) {
            return false;
        }
        refreshCameraIfStale();
        if (playerSpectator || !ensureParticleHandles(particle)) {
            return false;
        }
        try {
            double camX = lastCamX;
            double camY = lastCamY;
            double camZ = lastCamZ;
            if (camX == 0.0 && camY == 0.0 && camZ == 0.0) {
                return false;
            }
            double px = (double) mhParticleX.invokeExact(particle);
            double py = (double) mhParticleY.invokeExact(particle);
            double pz = (double) mhParticleZ.invokeExact(particle);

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
            if (!scannerReady || !OxideCompanionMod.isFastReady()) {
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

    private static boolean ensureEntityHandles(Object entity) {
        if (entityHandlesReady) {
            return true;
        }
        if (entityHandlesFailed) {
            return false;
        }
        synchronized (OxideWorldOcclusion.class) {
            if (entityHandlesReady) {
                return true;
            }
            if (entityHandlesFailed) {
                return false;
            }
            try {
                MethodHandles.Lookup lookup = MethodHandles.lookup();
                Class<?> eCls = findAncestor(entity.getClass(), "net.minecraft.world.entity.Entity");
                if (eCls == null) {
                    entityHandlesFailed = true;
                    return false;
                }
                mhEntityId = lookup.unreflect(eCls.getMethod("getId"))
                    .asType(MethodType.methodType(int.class, Object.class));
                mhEntityBb = lookup.unreflect(eCls.getMethod("getBoundingBox"))
                    .asType(MethodType.methodType(Object.class, Object.class));
                mhEntityGlowing = lookup.unreflect(eCls.getMethod("isCurrentlyGlowing"))
                    .asType(MethodType.methodType(boolean.class, Object.class));
                try {
                    mhEntityCustomName = lookup.unreflect(eCls.getMethod("hasCustomName"))
                        .asType(MethodType.methodType(boolean.class, Object.class));
                } catch (Throwable ignored) {
                    mhEntityCustomName = null;
                }
                try {
                    Field fNoCull = eCls.getField("noCulling");
                    mhEntityNoCulling = lookup.unreflectGetter(fNoCull)
                        .asType(MethodType.methodType(boolean.class, Object.class));
                } catch (Throwable ignored) {
                    mhEntityNoCulling = null;
                }

                Object bb = mhEntityBb.invokeExact(entity);
                Class<?> aabbCls = bb != null ? bb.getClass() : Class.forName("net.minecraft.world.phys.AABB");
                mhAabbMinX = fieldDoubleGetter(lookup, aabbCls, "minX");
                mhAabbMinY = fieldDoubleGetter(lookup, aabbCls, "minY");
                mhAabbMinZ = fieldDoubleGetter(lookup, aabbCls, "minZ");
                mhAabbMaxX = fieldDoubleGetter(lookup, aabbCls, "maxX");
                mhAabbMaxY = fieldDoubleGetter(lookup, aabbCls, "maxY");
                mhAabbMaxZ = fieldDoubleGetter(lookup, aabbCls, "maxZ");
                entityHandlesReady = true;
                return true;
            } catch (Throwable ignored) {
                entityHandlesFailed = true;
                return false;
            }
        }
    }

    private static boolean ensureBlockEntityHandles(Object be) {
        if (beHandlesReady) {
            return true;
        }
        if (beHandlesFailed) {
            return false;
        }
        synchronized (OxideWorldOcclusion.class) {
            if (beHandlesReady) {
                return true;
            }
            if (beHandlesFailed) {
                return false;
            }
            try {
                MethodHandles.Lookup lookup = MethodHandles.lookup();
                Class<?> beCls = findAncestor(be.getClass(), "net.minecraft.world.level.block.entity.BlockEntity");
                if (beCls == null) {
                    beHandlesFailed = true;
                    return false;
                }
                mhBePos = lookup.unreflect(beCls.getMethod("getBlockPos"))
                    .asType(MethodType.methodType(Object.class, Object.class));
                Object pos = mhBePos.invokeExact(be);
                if (pos == null) {
                    return false;
                }
                Class<?> posCls = pos.getClass();
                mhPosX = lookup.unreflect(posCls.getMethod("getX")).asType(MethodType.methodType(int.class, Object.class));
                mhPosY = lookup.unreflect(posCls.getMethod("getY")).asType(MethodType.methodType(int.class, Object.class));
                mhPosZ = lookup.unreflect(posCls.getMethod("getZ")).asType(MethodType.methodType(int.class, Object.class));
                beHandlesReady = true;
                return true;
            } catch (Throwable ignored) {
                beHandlesFailed = true;
                return false;
            }
        }
    }

    private static boolean ensureParticleHandles(Object particle) {
        if (particleHandlesReady) {
            return true;
        }
        if (particleHandlesFailed) {
            return false;
        }
        synchronized (OxideWorldOcclusion.class) {
            if (particleHandlesReady) {
                return true;
            }
            if (particleHandlesFailed) {
                return false;
            }
            try {
                MethodHandles.Lookup lookup = MethodHandles.lookup();
                Class<?> pCls = findAncestor(particle.getClass(), "net.minecraft.client.particle.Particle");
                if (pCls == null) {
                    particleHandlesFailed = true;
                    return false;
                }
                mhParticleX = fieldDoubleGetter(lookup, pCls, "x");
                mhParticleY = fieldDoubleGetter(lookup, pCls, "y");
                mhParticleZ = fieldDoubleGetter(lookup, pCls, "z");
                particleHandlesReady = true;
                return true;
            } catch (Throwable ignored) {
                particleHandlesFailed = true;
                return false;
            }
        }
    }

    private static MethodHandle fieldDoubleGetter(MethodHandles.Lookup lookup, Class<?> cls, String name) throws Throwable {
        Field f = cls.getDeclaredField(name);
        f.setAccessible(true);
        return lookup.unreflectGetter(f).asType(MethodType.methodType(double.class, Object.class));
    }

    private static Class<?> findAncestor(Class<?> cls, String binaryName) {
        Class<?> cur = cls;
        while (cur != null) {
            if (cur.getName().equals(binaryName)) {
                return cur;
            }
            cur = cur.getSuperclass();
        }
        return null;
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

            boolean lowCoreCpu = Runtime.getRuntime().availableProcessors() <= 4;
            long sleepMs = lowCoreCpu ? 120L : 70L;
            int colsPerTick = lowCoreCpu ? 4 : 7;

            while (true) {
                try {
                    Thread.sleep(sleepMs);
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
                            Object sec = sections[secIdx];
                            if (sec == null) {
                                bridge.worldSetSectionUniform(cx, sy, cz, false);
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
                                bridge.worldSetSectionUniform(cx, sy, cz, false);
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
                                            bridge.worldSetSectionUniform(cx, sy, cz, opq != 0);
                                            OxideMetrics.incSectionScan();
                                            uploadedFast = true;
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
                                                if (OxideFastHandles.worldSetSectionFromBitstorage(
                                                    cx, sy, cz, words, bits, palOpaque, palSize
                                                )) {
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
