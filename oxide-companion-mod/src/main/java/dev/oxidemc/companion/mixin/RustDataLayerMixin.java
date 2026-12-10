package dev.oxidemc.companion.mixin;

import dev.oxidemc.bridge.OxideFastHandles;
import dev.oxidemc.companion.OxideCompanionMod;
import dev.oxidemc.companion.OxideMetrics;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Accelerates 4-bit chunk lighting `DataLayer.packFilled(int)` (`byte[2048]`) via C2 constant-folded
 * Rust SIMD memset (`oxidemc_datalayer_fill`).
 */
@Mixin(targets = "net.minecraft.world.level.chunk.DataLayer", remap = false)
public abstract class RustDataLayerMixin {
    @Inject(method = "packFilled(I)[B", at = @At("HEAD"), cancellable = true, require = 0)
    private static void oxide$rustPackFilled(int value, CallbackInfoReturnable<byte[]> cir) {
        if (!OxideCompanionMod.isFastReady()) {
            return;
        }
        try {
            byte[] out = new byte[2048];
            if (OxideFastHandles.dataLayerFill(out, value)) {
                OxideMetrics.incLightOp();
                cir.setReturnValue(out);
            }
        } catch (Throwable ignored) {
            // Fall back to vanilla Java loop
        }
    }
}
