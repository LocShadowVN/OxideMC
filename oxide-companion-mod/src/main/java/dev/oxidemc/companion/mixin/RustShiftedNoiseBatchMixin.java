package dev.oxidemc.companion.mixin;

import dev.oxidemc.bridge.OxideFastHandles;
import dev.oxidemc.companion.OxideMetrics;
import dev.oxidemc.companion.OxidePerlinBridge;
import net.minecraft.world.level.levelgen.DensityFunction;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Zero-copy batch Rust evaluation for `DensityFunctions$ShiftedNoise.fillArray` (climate & terrain
 * router: temperature, vegetation, continentalness, erosion, weirdness).
 *
 * Replaces hundreds of individual NormalNoise samples per chunk slice with ONE `critical(true)`
 * call into `oxidemc_normal_noise_sample_batch`.
 */
@Mixin(targets = "net.minecraft.world.level.levelgen.DensityFunctions$ShiftedNoise", priority = 1200, remap = false)
public abstract class RustShiftedNoiseBatchMixin {
    @Shadow
    @Final
    private DensityFunction shiftX;

    @Shadow
    @Final
    private DensityFunction shiftY;

    @Shadow
    @Final
    private DensityFunction shiftZ;

    @Shadow
    @Final
    private double xzScale;

    @Shadow
    @Final
    private double yScale;

    @Shadow
    @Final
    private DensityFunction.NoiseHolder noise;

    @Unique
    private static final ThreadLocal<double[][]> OXIDE$SHIFTED_COORDS =
        ThreadLocal.withInitial(() -> new double[][] { new double[512], new double[512], new double[512] });

    @Unique
    private volatile long oxide$firstHandle;

    @Unique
    private long oxide$secondHandle;

    @Unique
    private double oxide$valueFactor;

    @Unique
    private void oxide$initShiftedNoise() {
        synchronized (this) {
            if (this.oxide$firstHandle != 0L) {
                return;
            }
            OxidePerlinBridge.NormalNoiseData data = OxidePerlinBridge.compileDensityNoiseHolder(this.noise);
            if (data != null) {
                this.oxide$secondHandle = data.secondHandle();
                this.oxide$valueFactor = data.valueFactor();
                this.oxide$firstHandle = data.firstHandle();
            } else {
                this.oxide$firstHandle = -1L;
            }
        }
    }

    @Inject(
        method = "fillArray([DLnet/minecraft/world/level/levelgen/DensityFunction$ContextProvider;)V",
        at = @At("HEAD"),
        cancellable = true,
        require = 0
    )
    private void oxide$rustShiftedNoiseFillArray(
        double[] out,
        DensityFunction.ContextProvider provider,
        CallbackInfo ci
    ) {
        if (out == null || provider == null || out.length < 4) {
            return;
        }
        long h1 = this.oxide$firstHandle;
        if (h1 == 0L) {
            this.oxide$initShiftedNoise();
            h1 = this.oxide$firstHandle;
        }
        if (h1 <= 0L) {
            return;
        }
        try {
            int n = out.length;
            double[][] bufs = OXIDE$SHIFTED_COORDS.get();
            if (bufs[0].length < n) {
                bufs[0] = new double[n];
                bufs[1] = new double[n];
                bufs[2] = new double[n];
            }
            double[] xs = bufs[0];
            double[] ys = bufs[1];
            double[] zs = bufs[2];
            double xzs = this.xzScale;
            double ysScale = this.yScale;
            DensityFunction sx = this.shiftX;
            DensityFunction sy = this.shiftY;
            DensityFunction sz = this.shiftZ;
            for (int i = 0; i < n; i++) {
                DensityFunction.FunctionContext ctx = provider.forIndex(i);
                xs[i] = ctx.blockX() * xzs + sx.compute(ctx);
                ys[i] = ctx.blockY() * ysScale + sy.compute(ctx);
                zs[i] = ctx.blockZ() * xzs + sz.compute(ctx);
            }
            long done = OxideFastHandles.normalNoiseSampleBatch(
                h1, this.oxide$secondHandle, this.oxide$valueFactor, xs, ys, zs, n, out
            );
            if (done == (long) n) {
                OxideMetrics.addNormalNoise(n);
                ci.cancel();
            }
        } catch (Throwable ignored) {
            // Fall back cleanly to vanilla Java
        }
    }
}
