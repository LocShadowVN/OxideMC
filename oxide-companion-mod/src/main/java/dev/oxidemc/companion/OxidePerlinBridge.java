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
        Class<?> ampCls = ampList.getClass();
        mAmpSize = ampCls.getMethod("size");
        mAmpGetDouble = ampCls.getMethod("getDouble", int.class);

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
        if (bridge == null || perlinNoise == null) {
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
            if (count <= 1) {
                // Single-octave Perlin stays fast in JIT without FFM boundary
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
            if (active < 2) {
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
}
