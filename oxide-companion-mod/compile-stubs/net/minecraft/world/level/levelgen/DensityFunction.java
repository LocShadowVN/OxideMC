package net.minecraft.world.level.levelgen;

public interface DensityFunction {
    interface FunctionContext {
        int blockX();
        int blockY();
        int blockZ();
    }

    interface ContextProvider {
        FunctionContext forIndex(int index);
    }

    final class NoiseHolder {
        public Object noise() {
            return null;
        }
    }
}
