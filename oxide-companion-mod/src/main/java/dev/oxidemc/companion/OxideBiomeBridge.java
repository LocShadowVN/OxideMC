package dev.oxidemc.companion;

import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodHandles;
import java.lang.invoke.MethodType;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import net.minecraft.core.Holder;
import net.minecraft.world.level.biome.Biome;

/**
 * Version-independent MethodHandle bridge for `BiomeManager.noiseBiomeSource`.
 *
 * Mojang changed the declared type of `noiseBiomeSource` across MC 26.x minor releases:
 * - MC 26.1–26.2: `BiomeManager$NoiseBiomeSource`
 * - MC 26.3: `BiomeResolver`
 * - MC 26.4+: `NoiseBiomeResolver`
 * Reading `noiseBiomeSource` dynamically avoids Mixin `@Shadow` descriptor mismatches completely.
 */
public final class OxideBiomeBridge {
    private static final MethodType GETTER_TYPE = MethodType.methodType(Object.class, Object.class);
    private static final MethodType RESOLVE_TYPE =
        MethodType.methodType(Object.class, Object.class, int.class, int.class, int.class);

    private static final class SourceHandles {
        final MethodHandle fieldGetter;
        final MethodHandle getNoiseBiome;

        SourceHandles(MethodHandle fieldGetter, MethodHandle getNoiseBiome) {
            this.fieldGetter = fieldGetter;
            this.getNoiseBiome = getNoiseBiome;
        }
    }

    private static final ClassValue<SourceHandles> HANDLES = new ClassValue<>() {
        @Override
        protected SourceHandles computeValue(Class<?> managerCls) {
            try {
                MethodHandles.Lookup lookup = MethodHandles.lookup();
                Field f = managerCls.getDeclaredField("noiseBiomeSource");
                f.setAccessible(true);
                MethodHandle getter = lookup.unreflectGetter(f).asType(GETTER_TYPE);
                MethodHandle resolver = null;
                try {
                    Method m = f.getType().getMethod("getNoiseBiome", int.class, int.class, int.class);
                    m.setAccessible(true);
                    resolver = lookup.unreflect(m).asType(RESOLVE_TYPE);
                } catch (Throwable ignored) {
                    // Field type may be non-public or declared method resolved lazily on runtime source class
                }
                return new SourceHandles(getter, resolver);
            } catch (Throwable t) {
                return null;
            }
        }
    };

    private static final ClassValue<MethodHandle> RUNTIME_RESOLVER = new ClassValue<>() {
        @Override
        protected MethodHandle computeValue(Class<?> sourceCls) {
            try {
                MethodHandles.Lookup lookup = MethodHandles.lookup();
                Method m = findGetNoiseBiome(sourceCls);
                if (m == null) {
                    return null;
                }
                m.setAccessible(true);
                return lookup.unreflect(m).asType(RESOLVE_TYPE);
            } catch (Throwable t) {
                return null;
            }
        }
    };

    public record BoundSource(Object source, MethodHandle resolver) {}

    private OxideBiomeBridge() {}

    public static BoundSource bind(Object biomeManager) {
        if (biomeManager == null) {
            return null;
        }
        try {
            SourceHandles handles = HANDLES.get(biomeManager.getClass());
            if (handles == null) {
                return null;
            }
            Object source = handles.fieldGetter.invokeExact(biomeManager);
            if (source == null) {
                return null;
            }
            MethodHandle resolver = handles.getNoiseBiome;
            if (resolver == null) {
                resolver = RUNTIME_RESOLVER.get(source.getClass());
                if (resolver == null) {
                    return null;
                }
            }
            return new BoundSource(source, resolver);
        } catch (Throwable t) {
            return null;
        }
    }

    @SuppressWarnings("unchecked")
    public static Holder<Biome> getNoiseBiome(BoundSource bound, int qx, int qy, int qz) throws Throwable {
        if (bound == null) {
            return null;
        }
        Object result = bound.resolver().invokeExact(bound.source(), qx, qy, qz);
        return (Holder<Biome>) result;
    }

    private static Method findGetNoiseBiome(Class<?> cls) {
        try {
            return cls.getMethod("getNoiseBiome", int.class, int.class, int.class);
        } catch (NoSuchMethodException ignored) {
            Class<?> cur = cls;
            while (cur != null) {
                try {
                    return cur.getDeclaredMethod("getNoiseBiome", int.class, int.class, int.class);
                } catch (NoSuchMethodException ignored2) {
                    cur = cur.getSuperclass();
                }
            }
            return null;
        }
    }

    @SuppressWarnings("unchecked")
    public static Holder<Biome> getNoiseBiome(Object biomeManager, int qx, int qy, int qz) throws Throwable {
        if (biomeManager == null) {
            return null;
        }
        SourceHandles handles = HANDLES.get(biomeManager.getClass());
        if (handles == null) {
            return null;
        }
        Object source = handles.fieldGetter.invokeExact(biomeManager);
        if (source == null) {
            return null;
        }
        MethodHandle resolver = handles.getNoiseBiome;
        if (resolver == null) {
            resolver = RUNTIME_RESOLVER.get(source.getClass());
            if (resolver == null) {
                return null;
            }
        }
        Object result = resolver.invokeExact(source, qx, qy, qz);
        return (Holder<Biome>) result;
    }
}
