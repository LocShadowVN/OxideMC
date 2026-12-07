package dev.oxidemc.companion.mixin;

import dev.oxidemc.companion.OxideWorldOcclusion;
import net.minecraft.client.particle.Particle;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Skips spawning particles >48 blocks away or hidden behind solid walls via Rust 3D DDA occlusion,
 * slashing particle tick + render overhead in caves, Nether, rain, and combat.
 */
@Mixin(targets = "net.minecraft.client.particle.ParticleEngine", remap = false)
public abstract class FastParticleCullMixin {
    @Inject(method = "add(Lnet/minecraft/client/particle/Particle;)V", at = @At("HEAD"), cancellable = true, require = 0)
    private void oxide$cullHiddenParticle(Particle particle, CallbackInfo ci) {
        if (OxideWorldOcclusion.shouldCullParticle(particle)) {
            ci.cancel();
        }
    }
}
