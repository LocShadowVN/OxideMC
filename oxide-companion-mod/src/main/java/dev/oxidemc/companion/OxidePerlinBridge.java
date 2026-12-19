package dev.oxidemc.companion;

import dev.oxidemc.bridge.OxideNativeBridge;
import java.lang.foreign.Arena;
import java.lang.foreign.MemorySegment;
import java.lang.foreign.ValueLayout;
import java.lang.ref.Cleaner;
import java.lang.reflect.Field;
import java.lang.reflect.Method;

/**
 * Compiles immutable Minecraft {@code PerlinNoise} instances into lock-free Rust multi-octave handles
 * with automatic GC cleanup via {@link Cleaner}.
 */
public final class OxidePerlinBridge {
    private static final Cleaner CLEANER = Cleaner.create();

    private static volatile boolean fieldsResolved;
    private static Field fNoiseLevels;
    private static Field fAmplitudes;
    private static Field fLowestFreqInput;
    private static Field fLowestFreqValue;
    private static Field fPerm;
    private static Field fXo;
    private static Field fYo;
    private static Field fZo;
    private static Method mAmpSize;
    private static Method mAmpGetDouble;

    private static volatile boolean normalFieldsResolved;
    private static Field fNormalFirst;
    private static Field fNormalSecond;
    private static Field fNormalValueFactor;

    private static volatile boolean blendedFieldsResolved;
    private static Field fBlendMain;
    private static Field fBlendMinLimit;
    private static Field fBlendMaxLimit;
    private static Field fBlendXzMult;
    private static Field fBlendYMult;
    private static Field fBlendXzFactor;
    private static Field fBlendYFactor;
    private static Field fBlendSmear;
    private static Method mPerlinGetOctave;

    private static volatile boolean simplexFieldsResolved;
    private static Field fSimplexLevels;
    private static Field fSimplexHighFreqIn;
    private static Field fSimplexHighFreqVal;
    private static Field fSimplexPerm;
    private static Field fSimplexXo;
    private static Field fSimplexYo;
    private static volatile Field fSingleSimplexPerm;
    private static volatile Method mNoiseHolderNoise;

    public record NormalNoiseData(long firstHandle, long secondHandle, double valueFactor) {}

    private OxidePerlinBridge() {}

    private static final class ReleaseAction implements Runnable {
        private final OxideNativeBridge bridge;
        private final long handle;

        ReleaseAction(OxideNativeBridge bridge, long handle) {
            this.bridge = bridge;
            this.handle = handle;
        }

        @Override
        public void run() {
            try {
                bridge.perlinFree(handle);
            } catch (Throwable ignored) {
                // Process shutting down or bridge already unloaded
            }
        }
    }

    private static synchronized void ensureFields(Object perlinNoise) throws Throwable {
        if (fieldsResolved) {
            return;
        }
        Class<?> cls = perlinNoise.getClass();
        fNoiseLevels = cls.getDeclaredField("noiseLevels");
        fNoiseLevels.setAccessible(true);
        fAmplitudes = cls.getDeclaredField("amplitudes");
        fAmplitudes.setAccessible(true);
        fLowestFreqInput = cls.getDeclaredField("lowestFreqInputFactor");
        fLowestFreqInput.setAccessible(true);
        fLowestFreqValue = cls.getDeclaredField("lowestFreqValueFactor");
        fLowestFreqValue.setAccessible(true);

        Object ampList = fAmplitudes.get(perlinNoise);
        Class<?> ampCls;
        try {
            ampCls = Class.forName("it.unimi.dsi.fastutil.doubles.DoubleList");
        } catch (ClassNotFoundException ignored) {
            ampCls = ampList.getClass();
        }
        mAmpSize = ampCls.getMethod("size");
        mAmpSize.setAccessible(true);
        mAmpGetDouble = ampCls.getMethod("getDouble", int.class);
        mAmpGetDouble.setAccessible(true);

        Class<?> improvedCls = fNoiseLevels.getType().getComponentType();
        fPerm = improvedCls.getDeclaredField("p");
        fPerm.setAccessible(true);
        fXo = improvedCls.getDeclaredField("xo");
        fXo.setAccessible(true);
        fYo = improvedCls.getDeclaredField("yo");
        fYo.setAccessible(true);
        fZo = improvedCls.getDeclaredField("zo");
        fZo.setAccessible(true);

        fieldsResolved = true;
    }

    /**
     * Compile a Minecraft {@code PerlinNoise} object into a Rust native handle (`0L` on fallback).
     */
    public static long compileHandle(Object perlinNoise) {
        OxideNativeBridge bridge = OxideCompanionMod.bridgeOrInit();
        if (bridge == null || !OxideCompanionMod.isFastReady() || perlinNoise == null) {
            return 0L;
        }
        try {
            ensureFields(perlinNoise);
            Object[] octaves = (Object[]) fNoiseLevels.get(perlinNoise);
            if (octaves == null || octaves.length == 0 || octaves.length > 64) {
                return 0L;
            }
            Object ampObj = fAmplitudes.get(perlinNoise);
            int ampCount = ((Integer) mAmpSize.invoke(ampObj)).intValue();
            int count = Math.min(octaves.length, ampCount);
            if (count < 3) {
                // 1–2 octave Perlin stays fastest inlined in HotSpot C2 without crossing FFM
                return 0L;
            }

            byte[] mask = new byte[count];
            double[] amps = new double[count];
            double[] xos = new double[count];
            double[] yos = new double[count];
            double[] zos = new double[count];
            byte[] perms = new byte[count * 256];

            int active = 0;
            for (int i = 0; i < count; i++) {
                amps[i] = ((Double) mAmpGetDouble.invoke(ampObj, i)).doubleValue();
                Object oct = octaves[i];
                if (oct != null) {
                    byte[] p = (byte[]) fPerm.get(oct);
                    if (p == null || p.length < 256) {
                        return 0L;
                    }
                    mask[i] = 1;
                    xos[i] = fXo.getDouble(oct);
                    yos[i] = fYo.getDouble(oct);
                    zos[i] = fZo.getDouble(oct);
                    System.arraycopy(p, 0, perms, i * 256, 256);
                    active++;
                }
            }
            if (active < 3) {
                return 0L;
            }

            double lowestFreqIn = fLowestFreqInput.getDouble(perlinNoise);
            double lowestFreqVal = fLowestFreqValue.getDouble(perlinNoise);

            try (Arena local = Arena.ofConfined()) {
                MemorySegment sMask = local.allocateFrom(ValueLayout.JAVA_BYTE, mask);
                MemorySegment sAmps = local.allocateFrom(ValueLayout.JAVA_DOUBLE, amps);
                MemorySegment sXos = local.allocateFrom(ValueLayout.JAVA_DOUBLE, xos);
                MemorySegment sYos = local.allocateFrom(ValueLayout.JAVA_DOUBLE, yos);
                MemorySegment sZos = local.allocateFrom(ValueLayout.JAVA_DOUBLE, zos);
                MemorySegment sPerms = local.allocateFrom(ValueLayout.JAVA_BYTE, perms);

                long handle = bridge.perlinCreate(
                    count, sMask, sAmps, sXos, sYos, sZos, sPerms, lowestFreqIn, lowestFreqVal
                );
                if (handle != 0L) {
                    CLEANER.register(perlinNoise, new ReleaseAction(bridge, handle));
                }
                return handle;
            }
        } catch (Throwable ignored) {
            return 0L;
        }
    }

    private static synchronized void ensureNormalFields(Object normalNoise) throws Throwable {
        if (normalFieldsResolved) {
            return;
        }
        Class<?> cls = normalNoise.getClass();
        fNormalFirst = cls.getDeclaredField("first");
        fNormalFirst.setAccessible(true);
        fNormalSecond = cls.getDeclaredField("second");
        fNormalSecond.setAccessible(true);
        fNormalValueFactor = cls.getDeclaredField("valueFactor");
        fNormalValueFactor.setAccessible(true);
        normalFieldsResolved = true;
    }

    /**
     * Compile both `first` and `second` PerlinNoise stacks inside a Minecraft `NormalNoise`
     * into a fused zero-allocation Rust dual-Perlin call (`null` on fallback).
     */
    public static NormalNoiseData compileNormalNoise(Object normalNoise) {
        if (normalNoise == null || OxideCompanionMod.bridgeOrInit() == null) {
            return null;
        }
        try {
            ensureNormalFields(normalNoise);
            Object first = fNormalFirst.get(normalNoise);
            Object second = fNormalSecond.get(normalNoise);
            double valueFactor = fNormalValueFactor.getDouble(normalNoise);
            long h1 = compileHandle(first);
            if (h1 == 0L) {
                return null;
            }
            long h2 = compileHandle(second);
            if (h2 == 0L) {
                return null;
            }
            return new NormalNoiseData(h1, h2, valueFactor);
        } catch (Throwable ignored) {
            return null;
        }
    }

    /**
     * Extract and compile the inner `NormalNoise` from a `DensityFunction.NoiseHolder` record (`null` on fallback).
     */
    public static NormalNoiseData compileDensityNoiseHolder(Object noiseHolder) {
        if (noiseHolder == null) {
            return null;
        }
        try {
            Method m = mNoiseHolderNoise;
            if (m == null) {
                synchronized (OxidePerlinBridge.class) {
                    m = mNoiseHolderNoise;
                    if (m == null) {
                        m = noiseHolder.getClass().getMethod("noise");
                        m.setAccessible(true);
                        mNoiseHolderNoise = m;
                    }
                }
            }
            Object normalNoise = m.invoke(noiseHolder);
            return normalNoise != null ? compileNormalNoise(normalNoise) : null;
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static synchronized void ensureBlendedFields(Object blended) throws Throwable {
        if (blendedFieldsResolved) {
            return;
        }
        Class<?> cls = blended.getClass();
        fBlendMain = cls.getDeclaredField("mainNoise");
        fBlendMain.setAccessible(true);
        fBlendMinLimit = cls.getDeclaredField("minLimitNoise");
        fBlendMinLimit.setAccessible(true);
        fBlendMaxLimit = cls.getDeclaredField("maxLimitNoise");
        fBlendMaxLimit.setAccessible(true);
        fBlendXzMult = cls.getDeclaredField("xzMultiplier");
        fBlendXzMult.setAccessible(true);
        fBlendYMult = cls.getDeclaredField("yMultiplier");
        fBlendYMult.setAccessible(true);
        fBlendXzFactor = cls.getDeclaredField("xzFactor");
        fBlendXzFactor.setAccessible(true);
        fBlendYFactor = cls.getDeclaredField("yFactor");
        fBlendYFactor.setAccessible(true);
        fBlendSmear = cls.getDeclaredField("smearScaleMultiplier");
        fBlendSmear.setAccessible(true);

        Object mainObj = fBlendMain.get(blended);
        mPerlinGetOctave = mainObj.getClass().getMethod("getOctaveNoise", int.class);
        mPerlinGetOctave.setAccessible(true);
        ensureFields(mainObj);
        blendedFieldsResolved = true;
    }

    /**
     * Compile a Minecraft `BlendedNoise` (8 main + 16 minLimit + 16 maxLimit = 40 octaves)
     * into one L1-cache-resident Rust handle (`0L` on fallback).
     */
    public static long compileBlendedNoise(Object blendedNoise) {
        OxideNativeBridge bridge = OxideCompanionMod.bridgeOrInit();
        if (bridge == null || !OxideCompanionMod.isFastReady() || blendedNoise == null) {
            return 0L;
        }
        try {
            ensureBlendedFields(blendedNoise);
            Object mainObj = fBlendMain.get(blendedNoise);
            Object minObj = fBlendMinLimit.get(blendedNoise);
            Object maxObj = fBlendMaxLimit.get(blendedNoise);
            if (mainObj == null || minObj == null || maxObj == null) {
                return 0L;
            }

            byte[] mask = new byte[40];
            double[] xos = new double[40];
            double[] yos = new double[40];
            double[] zos = new double[40];
            byte[] perms = new byte[40 * 256];

            int active = 0;
            for (int p = 0; p < 8; p++) {
                Object oct = mPerlinGetOctave.invoke(mainObj, p);
                if (fillImprovedOctave(oct, p, mask, xos, yos, zos, perms)) {
                    active++;
                }
            }
            for (int r = 0; r < 16; r++) {
                Object minOct = mPerlinGetOctave.invoke(minObj, r);
                if (fillImprovedOctave(minOct, 8 + r, mask, xos, yos, zos, perms)) {
                    active++;
                }
                Object maxOct = mPerlinGetOctave.invoke(maxObj, r);
                if (fillImprovedOctave(maxOct, 24 + r, mask, xos, yos, zos, perms)) {
                    active++;
                }
            }
            if (active == 0) {
                return 0L;
            }

            double xzMult = fBlendXzMult.getDouble(blendedNoise);
            double yMult = fBlendYMult.getDouble(blendedNoise);
            double xzFactor = fBlendXzFactor.getDouble(blendedNoise);
            double yFactor = fBlendYFactor.getDouble(blendedNoise);
            double smear = fBlendSmear.getDouble(blendedNoise);

            try (Arena local = Arena.ofConfined()) {
                MemorySegment sMask = local.allocateFrom(ValueLayout.JAVA_BYTE, mask);
                MemorySegment sXos = local.allocateFrom(ValueLayout.JAVA_DOUBLE, xos);
                MemorySegment sYos = local.allocateFrom(ValueLayout.JAVA_DOUBLE, yos);
                MemorySegment sZos = local.allocateFrom(ValueLayout.JAVA_DOUBLE, zos);
                MemorySegment sPerms = local.allocateFrom(ValueLayout.JAVA_BYTE, perms);

                long handle = bridge.blendedNoiseCreate(
                    sMask, sXos, sYos, sZos, sPerms,
                    xzMult, yMult, xzFactor, yFactor, smear
                );
                if (handle != 0L) {
                    CLEANER.register(blendedNoise, () -> {
                        try {
                            bridge.blendedNoiseFree(handle);
                        } catch (Throwable ignored) {}
                    });
                }
                return handle;
            }
        } catch (Throwable ignored) {
            return 0L;
        }
    }

    private static boolean fillImprovedOctave(
        Object oct,
        int slot,
        byte[] mask,
        double[] xos,
        double[] yos,
        double[] zos,
        byte[] perms
    ) throws IllegalAccessException {
        if (oct == null) {
            return false;
        }
        byte[] p = (byte[]) fPerm.get(oct);
        if (p == null || p.length < 256) {
            return false;
        }
        mask[slot] = 1;
        xos[slot] = fXo.getDouble(oct);
        yos[slot] = fYo.getDouble(oct);
        zos[slot] = fZo.getDouble(oct);
        System.arraycopy(p, 0, perms, slot * 256, 256);
        return true;
    }

    private static synchronized void ensureSimplexFields(Object perlinSimplex) throws Throwable {
        if (simplexFieldsResolved) {
            return;
        }
        Class<?> cls = perlinSimplex.getClass();
        fSimplexLevels = cls.getDeclaredField("noiseLevels");
        fSimplexLevels.setAccessible(true);
        fSimplexHighFreqIn = cls.getDeclaredField("highestFreqInputFactor");
        fSimplexHighFreqIn.setAccessible(true);
        fSimplexHighFreqVal = cls.getDeclaredField("highestFreqValueFactor");
        fSimplexHighFreqVal.setAccessible(true);

        Class<?> simplexCls = fSimplexLevels.getType().getComponentType();
        fSimplexPerm = simplexCls.getDeclaredField("p");
        fSimplexPerm.setAccessible(true);
        fSimplexXo = simplexCls.getDeclaredField("xo");
        fSimplexXo.setAccessible(true);
        fSimplexYo = simplexCls.getDeclaredField("yo");
        fSimplexYo.setAccessible(true);
        simplexFieldsResolved = true;
    }

    /**
     * Compile a multi-octave Minecraft `PerlinSimplexNoise` into a lock-free Rust 2D simplex handle (`0L` on fallback).
     */
    public static long compilePerlinSimplex(Object perlinSimplex) {
        OxideNativeBridge bridge = OxideCompanionMod.bridgeOrInit();
        if (bridge == null || !OxideCompanionMod.isFastReady() || perlinSimplex == null) {
            return 0L;
        }
        try {
            ensureSimplexFields(perlinSimplex);
            Object[] octaves = (Object[]) fSimplexLevels.get(perlinSimplex);
            if (octaves == null || octaves.length < 2 || octaves.length > 64) {
                return 0L;
            }
            int count = octaves.length;
            byte[] mask = new byte[count];
            double[] xos = new double[count];
            double[] yos = new double[count];
            byte[] perms = new byte[count * 256];

            int active = 0;
            for (int i = 0; i < count; i++) {
                Object oct = octaves[i];
                if (oct != null) {
                    int[] pInt = (int[]) fSimplexPerm.get(oct);
                    if (pInt == null || pInt.length < 256) {
                        return 0L;
                    }
                    mask[i] = 1;
                    xos[i] = fSimplexXo.getDouble(oct);
                    yos[i] = fSimplexYo.getDouble(oct);
                    int base = i * 256;
                    for (int k = 0; k < 256; k++) {
                        perms[base + k] = (byte) (pInt[k] & 255);
                    }
                    active++;
                }
            }
            if (active < 2) {
                return 0L;
            }

            double hiFreqIn = fSimplexHighFreqIn.getDouble(perlinSimplex);
            double hiFreqVal = fSimplexHighFreqVal.getDouble(perlinSimplex);

            try (Arena local = Arena.ofConfined()) {
                MemorySegment sMask = local.allocateFrom(ValueLayout.JAVA_BYTE, mask);
                MemorySegment sXos = local.allocateFrom(ValueLayout.JAVA_DOUBLE, xos);
                MemorySegment sYos = local.allocateFrom(ValueLayout.JAVA_DOUBLE, yos);
                MemorySegment sPerms = local.allocateFrom(ValueLayout.JAVA_BYTE, perms);

                long handle = bridge.perlinSimplexCreate(
                    count, sMask, sXos, sYos, sPerms, hiFreqIn, hiFreqVal
                );
                if (handle != 0L) {
                    CLEANER.register(perlinSimplex, () -> {
                        try {
                            bridge.perlinSimplexFree(handle);
                        } catch (Throwable ignored) {}
                    });
                }
                return handle;
            }
        } catch (Throwable ignored) {
            return 0L;
        }
    }

    /**
     * Compile a single-octave Minecraft `SimplexNoise` (2D & 3D) into a safe generational Rust handle (`0L` on fallback).
     */
    public static long compileSingleSimplex(Object simplexNoise) {
        OxideNativeBridge bridge = OxideCompanionMod.bridgeOrInit();
        if (bridge == null || !OxideCompanionMod.isFastReady() || simplexNoise == null) {
            return 0L;
        }
        try {
            Field fPerm = fSingleSimplexPerm;
            if (fPerm == null) {
                synchronized (OxidePerlinBridge.class) {
                    fPerm = fSingleSimplexPerm;
                    if (fPerm == null) {
                        fPerm = simplexNoise.getClass().getDeclaredField("p");
                        fPerm.setAccessible(true);
                        fSingleSimplexPerm = fPerm;
                    }
                }
            }
            int[] pInt = (int[]) fPerm.get(simplexNoise);
            if (pInt == null || pInt.length < 256) {
                return 0L;
            }
            byte[] perm = new byte[256];
            for (int i = 0; i < 256; i++) {
                perm[i] = (byte) (pInt[i] & 255);
            }
            try (Arena local = Arena.ofConfined()) {
                long handle = bridge.simplexCreate(local.allocateFrom(ValueLayout.JAVA_BYTE, perm));
                if (handle != 0L) {
                    CLEANER.register(simplexNoise, () -> {
                        try {
                            bridge.simplexFree(handle);
                        } catch (Throwable ignored) {}
                    });
                }
                return handle;
            }
        } catch (Throwable ignored) {
            return 0L;
        }
    }
}
