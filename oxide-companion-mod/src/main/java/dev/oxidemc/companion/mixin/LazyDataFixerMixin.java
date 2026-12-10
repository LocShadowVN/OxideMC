package dev.oxidemc.companion.mixin;

import dev.oxidemc.companion.OxideMetrics;
import java.util.Set;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.Executor;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Eliminates Minecraft's multi-second DataFixerUpper eager rule pre-compilation at startup
 * (works on all unobfuscated DFU builds from MC 1.19.4 through 26.x+).
 * Legacy worlds still upgrade safely on-demand; saves 3–12s boot time and ~150–250 MB RAM.
 */
@Mixin(targets = "com.mojang.datafixers.DataFixerBuilder$Result", priority = 1200, remap = false)
public abstract class LazyDataFixerMixin {
    @Inject(
        method = "optimize(Ljava/util/Set;Ljava/util/concurrent/Executor;)Ljava/util/concurrent/CompletableFuture;",
        at = @At("HEAD"),
        cancellable = true,
        require = 0
    )
    private void oxide$skipEagerDfuOptimize(
        Set<?> requiredTypes,
        Executor executor,
        CallbackInfoReturnable<CompletableFuture<?>> cir
    ) {
        OxideMetrics.markDfuSkipped();
        cir.setReturnValue(CompletableFuture.completedFuture(null));
    }
}
