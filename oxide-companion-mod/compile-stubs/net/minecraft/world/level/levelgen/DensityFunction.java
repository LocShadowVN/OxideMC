package net.minecraft.world.level.levelgen;

import net.minecraft.world.level.levelgen.synth.NormalNoise;

public interface DensityFunction {
    double compute(FunctionContext context);

    interface FunctionContext {
        int blockX();
        int blockY();
        int blockZ();
    }

    interface ContextProvider {
        FunctionContext forIndex(int index);
    }

    final class NoiseHolder {
        public NormalNoise noise() {
            return null;
        }
    }
}
