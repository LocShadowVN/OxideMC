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
                mhSecStates = lookup.unreflect(sCls.getMethod("getStates"))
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
                Class<?> dCls = dataObj.getClass();
                mhDataStorage = lookup.unreflect(dCls.getMethod("storage"))
                    .asType(MethodType.methodType(Object.class, Object.class));
                mhDataPalette = lookup.unreflect(dCls.getMethod("palette"))
                    .asType(MethodType.methodType(Object.class, Object.class));
                Class<?> palIface = dCls.getMethod("palette").getReturnType();
                mhPaletteSize = lookup.unreflect(palIface.getMethod("getSize"))
                    .asType(MethodType.methodType(int.class, Object.class));
                mhPaletteValueFor = lookup.unreflect(palIface.getMethod("valueFor", int.class))
                    .asType(MethodType.methodType(Object.class, Object.class, int.class));

                simpleBitStorageClass = Class.forName("net.minecraft.util.SimpleBitStorage");
                fBitStorageData = simpleBitStorageClass.getDeclaredField("data");
                fBitStorageData.setAccessible(true);
                fBitStorageBits = simpleBitStorageClass.getDeclaredField("bits");
                fBitStorageBits.setAccessible(true);

                handlesReady = true;
                return true;
            } catch (Throwable ignored) {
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
                mhIsAir = lookup.unreflect(stCls.getMethod("isAir"))
                    .asType(MethodType.methodType(boolean.class, Object.class));
                mhIsRandomlyTicking = lookup.unreflect(stCls.getMethod("isRandomlyTicking"))
                    .asType(MethodType.methodType(boolean.class, Object.class));
                mhGetFluidState = lookup.unreflect(stCls.getMethod("getFluidState"))
                    .asType(MethodType.methodType(Object.class, Object.class));
                Object sampleFluid = mhGetFluidState.invokeExact(blockState);
                if (sampleFluid == null) {
                    return false;
                }
                Class<?> flCls = sampleFluid.getClass();
                mhFluidIsEmpty = lookup.unreflect(flCls.getMethod("isEmpty"))
                    .asType(MethodType.methodType(boolean.class, Object.class));
                mhFluidIsTicking = lookup.unreflect(flCls.getMethod("isRandomlyTicking"))
                    .asType(MethodType.methodType(boolean.class, Object.class));
                stateHandlesReady = true;
                return true;
            } catch (Throwable ignored) {
                handlesFailed = true;
                return false;
            }
        }
    }

    private static byte classifyBlockState(Object state, IdentityHashMap<Object, Byte> cache) throws Throwable {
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
        if (!(boolean) mhIsAir.invokeExact(state)) {
            flags |= 1;
            if ((boolean) mhIsRandomlyTicking.invokeExact(state)) {
                flags |= 2;
            }
        }
        Object fluid = mhGetFluidState.invokeExact(state);
        if (fluid != null && !(boolean) mhFluidIsEmpty.invokeExact(fluid)) {
            flags |= 8;
            if ((boolean) mhFluidIsTicking.invokeExact(fluid)) {
                flags |= 4;
            }
        }
        byte val = (byte) flags;
        if (cache.size() < 8192) {
            cache.put(state, Byte.valueOf(val));
        }
        return val;
    }

    /**
     * Returns packed `nonEmpty | (tickingBlocks << 16) | (tickingFluids << 32)` or `-1L` to fall back to vanilla Java.
     */
    public static long countSectionBlocks(Object section) {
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
                int f = classifyBlockState(onlyState, cache) & 0xFF;
                long nonEmpty = (((f & 1) != 0 ? 4096L : 0L) + ((f & 8) != 0 ? 4096L : 0L));
                long tickBlk = (f & 2) != 0 ? 4096L : 0L;
                long tickFld = (f & 4) != 0 ? 4096L : 0L;
                OxideMetrics.incSectionScan();
                return nonEmpty | (tickBlk << 16) | (tickFld << 32);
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
                palFlags[pi] = classifyBlockState(st, cache);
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
