package dev.oxidemc.companion;

import dev.oxidemc.bridge.OxideFastHandles;
import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodHandles;
import java.lang.invoke.MethodType;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.Set;
import java.util.function.Predicate;

/**
 * Single-pass Rust BitStorage accelerator for `Heightmap.primeHeightmaps(ChunkAccess, Set)` (ABI v8).
 *
 * Replaces vanilla's nested `16 × 16 × 384` Java `getBlockState` + `Predicate.test` loop (~98k calls
 * per chunk) by scanning non-empty sections top-down, classifying ONLY the 4–30 unique palette states
 * once per section, and computing up to 8 heightmaps simultaneously in ONE zero-copy Rust SIMD
 * BitStorage pass (`oxidemc_compute_multi_heightmap_from_bitstorage`, ~1.1 µs/section) with early exit.
 */
public final class OxideHeightmapBridge {
    private static volatile boolean handlesReady;
    private static volatile boolean handlesFailed;

    private static MethodHandle mhGetOrCreateHeightmap;
    private static MethodHandle mhChunkMinY;
    private static MethodHandle mhChunkMinSectionY;
    private static MethodHandle mhChunkSections;
    private static Field fHeightmapIsOpaque;
    private static MethodHandle mhSetFirstAvailable;

    private static MethodHandle mhSecHasOnlyAir;
    private static MethodHandle mhSecStates;
    private static MethodHandle mhSecGetBlockState;
    private static Field fContainerData;
    private static MethodHandle mhDataStorage;
    private static MethodHandle mhDataPalette;
    private static MethodHandle mhPaletteSize;
    private static MethodHandle mhPaletteValueFor;
    private static Class<?> simpleBitStorageClass;
    private static Field fBitStorageData;
    private static Field fBitStorageBits;

    private static final ThreadLocal<byte[]> PALETTE_MASK_BUF = ThreadLocal.withInitial(() -> new byte[256]);
    private static final ThreadLocal<byte[]> MULTI_HEIGHTS_BUF = ThreadLocal.withInitial(() -> new byte[8 * 256]);
    private static final ThreadLocal<boolean[]> RESOLVED_BUF = ThreadLocal.withInitial(() -> new boolean[8 * 256]);

    private OxideHeightmapBridge() {}

    private static boolean ensureHandles(Object chunk, Object sampleHeightmap, Object sampleSection) {
        if (handlesReady) {
            return true;
        }
        if (handlesFailed) {
            return false;
        }
        synchronized (OxideHeightmapBridge.class) {
            if (handlesReady) {
                return true;
            }
            if (handlesFailed) {
                return false;
            }
            try {
                MethodHandles.Lookup lookup = MethodHandles.lookup();
                Class<?> chunkCls = Class.forName("net.minecraft.world.level.chunk.ChunkAccess");
                Class<?> hmTypesCls = Class.forName("net.minecraft.world.level.levelgen.Heightmap$Types");
                mhGetOrCreateHeightmap = lookup.unreflect(chunkCls.getMethod("getOrCreateHeightmapUnprimed", hmTypesCls))
                    .asType(MethodType.methodType(Object.class, Object.class, Object.class));
                Method mMinY;
                try {
                    mMinY = chunkCls.getMethod("getMinY");
                } catch (NoSuchMethodException ignored) {
                    mMinY = chunkCls.getMethod("getMinBuildHeight");
                }
                mhChunkMinY = lookup.unreflect(mMinY)
                    .asType(MethodType.methodType(int.class, Object.class));
                Method mMinSecY;
                try {
                    mMinSecY = chunkCls.getMethod("getMinSectionY");
                } catch (NoSuchMethodException ignored) {
                    mMinSecY = chunkCls.getMethod("getMinSection");
                }
                mhChunkMinSectionY = lookup.unreflect(mMinSecY)
                    .asType(MethodType.methodType(int.class, Object.class));
                mhChunkSections = lookup.unreflect(chunkCls.getMethod("getSections"))
                    .asType(MethodType.methodType(Object[].class, Object.class));

                Class<?> hmCls = sampleHeightmap.getClass();
                fHeightmapIsOpaque = hmCls.getDeclaredField("isOpaque");
                fHeightmapIsOpaque.setAccessible(true);
                Method mSet;
                try {
                    mSet = hmCls.getDeclaredMethod("setFirstAvailable", int.class, int.class, int.class);
                } catch (NoSuchMethodException ignored) {
                    // MC 26.4+ renamed setFirstAvailable(int, int, int) -> setHeight(int, int, int)
                    mSet = hmCls.getDeclaredMethod("setHeight", int.class, int.class, int.class);
                }
                mSet.setAccessible(true);
                mhSetFirstAvailable = lookup.unreflect(mSet)
                    .asType(MethodType.methodType(void.class, Object.class, int.class, int.class, int.class));

                Class<?> secCls = sampleSection.getClass();
                mhSecHasOnlyAir = lookup.unreflect(secCls.getMethod("hasOnlyAir"))
                    .asType(MethodType.methodType(boolean.class, Object.class));
                mhSecStates = lookup.unreflect(secCls.getMethod("getStates"))
                    .asType(MethodType.methodType(Object.class, Object.class));
                mhSecGetBlockState = lookup.unreflect(secCls.getMethod("getBlockState", int.class, int.class, int.class))
                    .asType(MethodType.methodType(Object.class, Object.class, int.class, int.class, int.class));

                Object statesObj = mhSecStates.invokeExact(sampleSection);
                if (statesObj == null) {
                    return false;
                }
                fContainerData = statesObj.getClass().getDeclaredField("data");
                fContainerData.setAccessible(true);
                Object dataObj = fContainerData.get(statesObj);
                if (dataObj == null) {
                    return false;
                }
                // PalettedContainer.Data is a package-private record: read declared fields via setAccessible(true)
                Class<?> dCls = dataObj.getClass();
                Field fStorage = dCls.getDeclaredField("storage");
                fStorage.setAccessible(true);
                mhDataStorage = lookup.unreflectGetter(fStorage)
                    .asType(MethodType.methodType(Object.class, Object.class));
                Field fPalette = dCls.getDeclaredField("palette");
                fPalette.setAccessible(true);
                mhDataPalette = lookup.unreflectGetter(fPalette)
                    .asType(MethodType.methodType(Object.class, Object.class));
                Class<?> palIface = fPalette.getType();
                Method mPalSize = palIface.getMethod("getSize");
                mPalSize.setAccessible(true);
                mhPaletteSize = lookup.unreflect(mPalSize)
                    .asType(MethodType.methodType(int.class, Object.class));
                Method mPalVal = palIface.getMethod("valueFor", int.class);
                mPalVal.setAccessible(true);
                mhPaletteValueFor = lookup.unreflect(mPalVal)
                    .asType(MethodType.methodType(Object.class, Object.class, int.class));

                simpleBitStorageClass = Class.forName("net.minecraft.util.SimpleBitStorage");
                fBitStorageData = simpleBitStorageClass.getDeclaredField("data");
                fBitStorageData.setAccessible(true);
                fBitStorageBits = simpleBitStorageClass.getDeclaredField("bits");
                fBitStorageBits.setAccessible(true);

                handlesReady = true;
                return true;
            } catch (Throwable t) {
                System.err.println("[OxideCompanion] WARN: Heightmap bridge init failed: " + t);
                handlesFailed = true;
                return false;
            }
        }
    }

    /**
     * Prime all requested heightmaps on `chunk` in Rust. Returns `true` when completed with 100%
     * vanilla parity, or `false` to fall back cleanly to vanilla Java.
     */
    @SuppressWarnings("unchecked")
    public static boolean primeHeightmaps(Object chunk, Set<?> types) {
        if (chunk == null || types == null || types.isEmpty() || types.size() > 8) {
            return false;
        }
        if (!OxideCompanionMod.isFastReady()) {
            OxideCompanionMod.bridgeOrInit();
            if (!OxideCompanionMod.isFastReady()) {
                return false;
            }
        }
        if (handlesFailed) {
            return false;
        }
        try {
            if (!handlesReady) {
                // Bootstrap handles lazily on first call using chunk's first type & first non-null section
                Class<?> chunkCls = Class.forName("net.minecraft.world.level.chunk.ChunkAccess");
                Object[] secs = (Object[]) chunkCls.getMethod("getSections").invoke(chunk);
                Object sampleSec = null;
                if (secs != null) {
                    for (Object s : secs) {
                        if (s != null) {
                            sampleSec = s;
                            break;
                        }
                    }
                }
                if (sampleSec == null) {
                    return false;
                }
                Class<?> hmTypesCls = Class.forName("net.minecraft.world.level.levelgen.Heightmap$Types");
                Object firstType = types.iterator().next();
                Object sampleHm = chunkCls.getMethod("getOrCreateHeightmapUnprimed", hmTypesCls).invoke(chunk, firstType);
                if (sampleHm == null || !ensureHandles(chunk, sampleHm, sampleSec)) {
                    return false;
                }
            }

            int mapCount = types.size();
            Object[] maps = new Object[mapCount];
            Predicate<Object>[] preds = new Predicate[mapCount];
            int idx = 0;
            for (Object type : types) {
                Object hm = mhGetOrCreateHeightmap.invokeExact(chunk, type);
                if (hm == null) {
                    return false;
                }
                maps[idx] = hm;
                preds[idx] = (Predicate<Object>) fHeightmapIsOpaque.get(hm);
                idx++;
            }

            Object[] sections = (Object[]) mhChunkSections.invokeExact(chunk);
            if (sections == null || sections.length == 0) {
                return false;
            }
            int minY = (int) mhChunkMinY.invokeExact(chunk);
            int minSecY = (int) mhChunkMinSectionY.invokeExact(chunk);

            boolean[] resolved = RESOLVED_BUF.get();
            java.util.Arrays.fill(resolved, 0, mapCount * 256, false);
            int[] remaining = new int[mapCount];
            java.util.Arrays.fill(remaining, 256);
            int totalRemaining = mapCount * 256;

            byte[] palBitmasks = PALETTE_MASK_BUF.get();
            byte[] flatHeights = MULTI_HEIGHTS_BUF.get();

            for (int secIdx = sections.length - 1; secIdx >= 0 && totalRemaining > 0; secIdx--) {
                Object sec = sections[secIdx];
                if (sec == null || (boolean) mhSecHasOnlyAir.invokeExact(sec)) {
                    continue;
                }
                int sectionBaseY = (minSecY + secIdx) << 4;

                Object statesObj = mhSecStates.invokeExact(sec);
                Object dataObj = statesObj != null ? fContainerData.get(statesObj) : null;
                if (dataObj == null) {
                    return false;
                }
                Object palObj = mhDataPalette.invokeExact(dataObj);
                int palSize = (int) mhPaletteSize.invokeExact(palObj);

                if (palSize == 1) {
                    Object onlyState = mhPaletteValueFor.invokeExact(palObj, 0);
                    int topY = sectionBaseY + 16;
                    for (int h = 0; h < mapCount; h++) {
                        if (remaining[h] > 0 && preds[h].test(onlyState)) {
                            int base = h << 8;
                            Object hm = maps[h];
                            for (int col = 0; col < 256; col++) {
                                if (!resolved[base + col]) {
                                    resolved[base + col] = true;
                                    mhSetFirstAvailable.invokeExact(hm, col & 15, col >>> 4, topY);
                                    totalRemaining--;
                                }
                            }
                            remaining[h] = 0;
                        }
                    }
                    continue;
                }

                Object storageObj = mhDataStorage.invokeExact(dataObj);
                if (palSize > 1 && palSize <= palBitmasks.length
                    && storageObj != null && simpleBitStorageClass.isInstance(storageObj)) {
                    long[] words = (long[]) fBitStorageData.get(storageObj);
                    int bits = fBitStorageBits.getInt(storageObj);
                    if (words != null && words.length > 0 && bits > 0 && bits <= 16) {
                        int activeUnion = 0;
                        for (int pi = 0; pi < palSize; pi++) {
                            Object st = mhPaletteValueFor.invokeExact(palObj, pi);
                            int m = 0;
                            for (int h = 0; h < mapCount; h++) {
                                if (remaining[h] > 0 && preds[h].test(st)) {
                                    m |= (1 << h);
                                }
                            }
                            palBitmasks[pi] = (byte) m;
                            activeUnion |= m;
                        }
                        if (activeUnion == 0) {
                            continue;
                        }
                        if (OxideFastHandles.computeMultiHeightmapFromBitstorage(
                            words, bits, palBitmasks, palSize, mapCount, flatHeights
                        )) {
                            for (int h = 0; h < mapCount; h++) {
                                if ((activeUnion & (1 << h)) == 0 || remaining[h] == 0) {
                                    continue;
                                }
                                int base = h << 8;
                                Object hm = maps[h];
                                for (int col = 0; col < 256; col++) {
                                    if (!resolved[base + col]) {
                                        int rel = flatHeights[base + col] & 0xFF;
                                        if (rel != 0) {
                                            resolved[base + col] = true;
                                            mhSetFirstAvailable.invokeExact(hm, col & 15, col >>> 4, sectionBaseY + rel);
                                            remaining[h]--;
                                            totalRemaining--;
                                        }
                                    }
                                }
                            }
                            continue;
                        }
                    }
                }

                // Rare GlobalPalette (>256 unique states in 1 section): exact local top-down scan for this section only
                for (int y = 15; y >= 0 && totalRemaining > 0; y--) {
                    int worldYPlus1 = sectionBaseY + y + 1;
                    for (int z = 0; z < 16; z++) {
                        int zOff = z << 4;
                        for (int x = 0; x < 16; x++) {
                            int col = zOff | x;
                            Object st = null;
                            for (int h = 0; h < mapCount; h++) {
                                int slot = (h << 8) | col;
                                if (!resolved[slot]) {
                                    if (st == null) {
                                        st = mhSecGetBlockState.invokeExact(sec, x, y, z);
                                    }
                                    if (preds[h].test(st)) {
                                        resolved[slot] = true;
                                        mhSetFirstAvailable.invokeExact(maps[h], x, z, worldYPlus1);
                                        remaining[h]--;
                                        totalRemaining--;
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Fill any remaining completely air columns with minY (exact vanilla parity)
            if (totalRemaining > 0) {
                for (int h = 0; h < mapCount; h++) {
                    if (remaining[h] == 0) {
                        continue;
                    }
                    int base = h << 8;
                    Object hm = maps[h];
                    for (int col = 0; col < 256; col++) {
                        if (!resolved[base + col]) {
                            mhSetFirstAvailable.invokeExact(hm, col & 15, col >>> 4, minY);
                        }
                    }
                }
            }

            OxideMetrics.incHeightmapPrimed();
            return true;
        } catch (Throwable ignored) {
            return false;
        }
    }
}
