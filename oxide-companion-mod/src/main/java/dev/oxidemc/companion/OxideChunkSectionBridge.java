package dev.oxidemc.companion;

import dev.oxidemc.bridge.OxideFastHandles;
import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodHandles;
import java.lang.invoke.MethodType;
import java.lang.reflect.Field;
import java.util.IdentityHashMap;

/**
 * Zero-allocation Rust bridge for `LevelChunkSection.recalcBlockCounts()` (ABI v7).
 *
 * Classifies only the 4–30 unique BlockStates in `PalettedContainer.palette` (cached in a thread-local
 * `IdentityHashMap`) and scans all 4,096 voxels directly in Rust from `SimpleBitStorage.data` (~0.8 µs).
 */
public final class OxideChunkSectionBridge {
    private static volatile boolean handlesReady;
    private static volatile boolean handlesFailed;

    private static MethodHandle mhSecStates;
    private static Field fContainerData;
    private static MethodHandle mhDataStorage;
    private static MethodHandle mhDataPalette;
    private static MethodHandle mhPaletteSize;
    private static MethodHandle mhPaletteValueFor;
    private static Field fBitStorageData;
    private static Field fBitStorageBits;
    private static Class<?> simpleBitStorageClass;

    private static volatile boolean stateHandlesReady;
    private static MethodHandle mhIsAir;
    private static MethodHandle mhIsRandomlyTicking;
    private static MethodHandle mhGetFluidState;
    private static MethodHandle mhFluidIsEmpty;
    private static MethodHandle mhFluidIsTicking;

    private static final ThreadLocal<IdentityHashMap<Object, Byte>> STATE_FLAG_CACHE =
        ThreadLocal.withInitial(() -> new IdentityHashMap<>(512));
    private static final ThreadLocal<byte[]> PALETTE_FLAGS_BUF =
        ThreadLocal.withInitial(() -> new byte[256]);

    private OxideChunkSectionBridge() {}

    private static boolean ensureHandles(Object section) {
        if (handlesReady) {
            return true;
        }
        if (handlesFailed) {
            return false;
        }
        synchronized (OxideChunkSectionBridge.class) {
            if (handlesReady) {
                return true;
            }
            if (handlesFailed) {
                return false;
            }
            try {
                MethodHandles.Lookup lookup = MethodHandles.lookup();
                Class<?> sCls = section.getClass();
                java.lang.reflect.Method mStates = sCls.getMethod("getStates");
                mStates.setAccessible(true);
                mhSecStates = lookup.unreflect(mStates)
                    .asType(MethodType.methodType(Object.class, Object.class));
                Object statesObj = mhSecStates.invokeExact(section);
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
                java.lang.reflect.Method mPalSize = palIface.getMethod("getSize");
                mPalSize.setAccessible(true);
                mhPaletteSize = lookup.unreflect(mPalSize)
                    .asType(MethodType.methodType(int.class, Object.class));
                java.lang.reflect.Method mPalVal = palIface.getMethod("valueFor", int.class);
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
                System.err.println("[OxideCompanion] WARN: ChunkSection bridge init failed: " + t);
                handlesFailed = true;
                return false;
            }
        }
    }

    private static boolean ensureStateHandles(Object blockState) {
        if (stateHandlesReady) {
            return true;
        }
        synchronized (OxideChunkSectionBridge.class) {
            if (stateHandlesReady) {
                return true;
            }
            try {
                MethodHandles.Lookup lookup = MethodHandles.lookup();
                Class<?> stCls = blockState.getClass();
                java.lang.reflect.Method mIsAir = stCls.getMethod("isAir");
                mIsAir.setAccessible(true);
                mhIsAir = lookup.unreflect(mIsAir)
                    .asType(MethodType.methodType(boolean.class, Object.class));
                java.lang.reflect.Method mTicking = stCls.getMethod("isRandomlyTicking");
                mTicking.setAccessible(true);
                mhIsRandomlyTicking = lookup.unreflect(mTicking)
                    .asType(MethodType.methodType(boolean.class, Object.class));
                java.lang.reflect.Method mFluid = stCls.getMethod("getFluidState");
                mFluid.setAccessible(true);
                mhGetFluidState = lookup.unreflect(mFluid)
                    .asType(MethodType.methodType(Object.class, Object.class));
                Object sampleFluid = mhGetFluidState.invokeExact(blockState);
                if (sampleFluid == null) {
                    return false;
                }
                Class<?> flCls = sampleFluid.getClass();
                java.lang.reflect.Method mFlEmpty = flCls.getMethod("isEmpty");
                mFlEmpty.setAccessible(true);
                mhFluidIsEmpty = lookup.unreflect(mFlEmpty)
                    .asType(MethodType.methodType(boolean.class, Object.class));
                java.lang.reflect.Method mFlTicking = flCls.getMethod("isRandomlyTicking");
                mFlTicking.setAccessible(true);
                mhFluidIsTicking = lookup.unreflect(mFlTicking)
                    .asType(MethodType.methodType(boolean.class, Object.class));
                stateHandlesReady = true;
                return true;
            } catch (Throwable t) {
                System.err.println("[OxideCompanion] WARN: BlockState bridge init failed: " + t);
                handlesFailed = true;
                return false;
            }
        }
    }

    private static byte classifyBlockState(
        Object state,
        IdentityHashMap<Object, Byte> cache,
        boolean skipFluidOnAir
    ) throws Throwable {
        if (state == null) {
            return 0;
        }
        Byte cached = cache.get(state);
        if (cached != null) {
            return cached.byteValue();
        }
        if (!ensureStateHandles(state)) {
            throw new IllegalStateException("BlockState handles unavailable");
        }
        int flags = 0;
        boolean air = (boolean) mhIsAir.invokeExact(state);
        if (!air) {
            flags |= 1;
            if ((boolean) mhIsRandomlyTicking.invokeExact(state)) {
                flags |= 2;
            }
        }
        if (!skipFluidOnAir || !air) {
            Object fluid = mhGetFluidState.invokeExact(state);
            if (fluid != null && !(boolean) mhFluidIsEmpty.invokeExact(fluid)) {
                flags |= 8;
                if ((boolean) mhFluidIsTicking.invokeExact(fluid)) {
                    flags |= 4;
                }
            }
        }
        byte val = (byte) flags;
        if (cache.size() < 8192) {
            cache.put(state, Byte.valueOf(val));
        }
        return val;
    }

    /**
     * Returns packed `nonEmptyLegacy | (tickingBlocks << 16) | (tickingFluids << 32) | (fluidCount << 48)`,
     * or `-1L` to fall back to vanilla Java.
     */
    public static long countSectionBlocks(Object section) {
        return countSectionBlocks(section, false);
    }

    public static long countSectionBlocks(Object section, boolean separateFluidCount) {
        if (section == null) {
            return -1L;
        }
        if (!OxideCompanionMod.isFastReady()) {
            OxideCompanionMod.bridgeOrInit();
            if (!OxideCompanionMod.isFastReady()) {
                return -1L;
            }
        }
        if (!ensureHandles(section)) {
            return -1L;
        }
        try {
            Object statesObj = mhSecStates.invokeExact(section);
            if (statesObj == null) {
                return -1L;
            }
            Object dataObj = fContainerData.get(statesObj);
            if (dataObj == null) {
                return -1L;
            }
            Object palObj = mhDataPalette.invokeExact(dataObj);
            if (palObj == null) {
                return -1L;
            }
            int palSize = (int) mhPaletteSize.invokeExact(palObj);
            if (palSize <= 0 || palSize > 256) {
                return -1L;
            }
            IdentityHashMap<Object, Byte> cache = STATE_FLAG_CACHE.get();
            if (palSize == 1) {
                Object onlyState = mhPaletteValueFor.invokeExact(palObj, 0);
                int f = classifyBlockState(onlyState, cache, separateFluidCount) & 0xFF;
                long fluidCnt = (f & 8) != 0 ? 4096L : 0L;
                long nonEmpty = ((f & 1) != 0 ? 4096L : 0L) + fluidCnt;
                long tickBlk = (f & 2) != 0 ? 4096L : 0L;
                long tickFld = (f & 4) != 0 ? 4096L : 0L;
                OxideMetrics.incSectionScan();
                return nonEmpty | (tickBlk << 16) | (tickFld << 32) | (fluidCnt << 48);
            }

            Object storageObj = mhDataStorage.invokeExact(dataObj);
            if (storageObj == null || !simpleBitStorageClass.isInstance(storageObj)) {
                return -1L;
            }
            long[] words = (long[]) fBitStorageData.get(storageObj);
            int bits = fBitStorageBits.getInt(storageObj);
            if (words == null || words.length == 0 || bits <= 0 || bits > 16) {
                return -1L;
            }

            byte[] palFlags = PALETTE_FLAGS_BUF.get();
            for (int pi = 0; pi < palSize; pi++) {
                Object st = mhPaletteValueFor.invokeExact(palObj, pi);
                palFlags[pi] = classifyBlockState(st, cache, separateFluidCount);
            }

            long packed = OxideFastHandles.countSectionBlocksFromBitstorage(words, bits, palFlags, palSize);
            if (packed != -1L) {
                OxideMetrics.incSectionScan();
            }
            return packed;
        } catch (Throwable ignored) {
            return -1L;
        }
    }
}
