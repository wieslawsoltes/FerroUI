//! Pure bitmap effect contracts, immutable effects, custom shader/graph
//! descriptions, effect images, and built-in effect library values.

mod custom_effect;
pub mod custom_effect_graph;
#[allow(dead_code)]
mod custom_effect_invocation;
mod custom_effect_registry;
mod custom_effect_shader;
mod effect_extensions;
mod effect_image;
mod i_blur_effect;
mod i_drop_shadow_effect;
mod i_effect;
mod immutable_luminance_to_alpha_effect;
pub mod library;

pub use custom_effect::{
    CustomEffect, EffectParameterValue, ImmutableCustomEffect, CUSTOM_EFFECT_CONTENT,
};
#[doc(hidden)]
pub use custom_effect::normalize_identifier;
pub use custom_effect_registry::{CustomEffectRegistrationError, CustomEffectRegistry};
pub use custom_effect_shader::{
    register_idle_custom_effect_shader_prewarm, shader_uniform_name, shader_uniform_name_matches,
    ShaderEffectDescription, ShaderEffectGlslParts, ShaderEffectGlslStages, ShaderEffectMode, ShaderEffectPadding,
    ShaderUniformType, ShaderUniformValue, MAX_SHADER_CHILDREN, SHADER_LAYER_SCALE, SHADER_LAYER_SIZE,
    SHADER_WGSL_CHILDREN_BINDING, SHADER_WGSL_CONTENT_BINDING, SHADER_WGSL_FRAGMENT_ENTRY, SHADER_WGSL_PASS_BINDING,
    SHADER_WGSL_UNIFORMS_BINDING, SHADER_WGSL_VERTEX_ENTRY,
};
pub use effect_extensions::EffectExtensions;
pub use effect_image::{EffectImage, EffectImagePixels, EffectImageWeak, IEffectImageBitmap};
#[doc(hidden)]
pub use effect_image::sample_image;
pub use i_blur_effect::{IBlurEffect, ImmutableBlurEffect};
pub use i_drop_shadow_effect::{
    IDirectionDropShadowEffect, IDropShadowEffect, ImmutableDropShadowDirectionEffect, ImmutableDropShadowEffect,
};
pub use i_effect::{IEffect, IImmutableEffect, IMutableEffect};
pub use immutable_luminance_to_alpha_effect::ImmutableLuminanceToAlphaEffect;
#[doc(hidden)]
pub mod shader_hot_reload;
