package dev.oxidemc.companion.mixin;

import dev.oxidemc.bridge.OxideNativeBridge;
import dev.oxidemc.companion.OxideCompanionMod;
import dev.oxidemc.companion.OxideMetrics;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Accelerates Minecraft chunk palette unpacking (`SimpleBitStorage.unpack(int[])`) via
 * zero-copy Java 25 FFM `Linker.Option.critical(true)` into Rust monomorphized SIMD loops.
 * 100% bit-exact vanilla parity; accelerates both Sodium and vanilla chunk loading/meshing.
 */
@Mixin(targets = "net.minecraft.util.SimpleBitStorage", remap = false)
public abstract class RustBitStorageMixin {
    @Shadow
    @Final
    private long[] data;

    @Shadow
    @Final
    private int bits;

    @Shadow
    @Final
    private int size;

    @Inject(method = "unpack([I)V", at = @At("HEAD"), cancellable = true, require = 0)
    private void oxide$rustZeroCopyUnpack(int[] out, CallbackInfo ci) {
        if (out == null || this.size < 64 || out.length < this.size || this.bits < 1 || this.bits > 32) {
            return;
        }
        OxideNativeBridge bridge = OxideCompanionMod.bridgeOrInit();
        if (bridge == null) {
            return;
        }
        try {
            long unpacked = bridge.unpackBitStorageU32(this.data, this.bits, this.size, out);
            if (unpacked == (long) this.size) {
                OxideMetrics.incBitStorage();
                ci.cancel();
            }
        } catch (Throwable ignored) {
            // Fall back seamlessly to vanilla Java loop
        }
    }
}
