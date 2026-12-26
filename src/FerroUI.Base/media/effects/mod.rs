//! Bitmap effects applied to visuals and drawings: the built-in blur and
//! drop shadow, and custom effects (#455, docs/porting/custom-effects.md).

pub use ferroui_rendering_contracts::media::effects::{
    custom_effect_graph, register_idle_custom_effect_shader_prewarm, sample_image, shader_uniform_name,
    shader_uniform_name_matches, CustomEffect, CustomEffectRegistrationError, CustomEffectRegistry, EffectExtensions,
    EffectImage, EffectImagePixels, EffectImageWeak, EffectParameterValue, IEffectImageBitmap, ImmutableCustomEffect,
    ImmutableLuminanceToAlphaEffect, ShaderEffectDescription, ShaderEffectGlslParts, ShaderEffectGlslStages,
    ShaderEffectMode, ShaderEffectPadding, ShaderUniformType, ShaderUniformValue, CUSTOM_EFFECT_CONTENT,
    MAX_SHADER_CHILDREN, SHADER_LAYER_SCALE, SHADER_LAYER_SIZE, SHADER_WGSL_CHILDREN_BINDING,
    SHADER_WGSL_CONTENT_BINDING, SHADER_WGSL_FRAGMENT_ENTRY, SHADER_WGSL_PASS_BINDING, SHADER_WGSL_UNIFORMS_BINDING,
    SHADER_WGSL_VERTEX_ENTRY,
};

mod blur_effect;
mod custom_effect;
#[cfg(test)]
mod custom_effect_shader_tests;
#[cfg(test)]
mod custom_effect_tests;
mod drop_shadow_effect;
mod effect;
#[cfg(test)]
mod effect_image_tests;
mod effect_input;
mod i_blur_effect;
mod i_drop_shadow_effect;
mod i_effect;
#[cfg(test)]
mod interactive_effect_tests;
pub mod library;
#[cfg(test)]
mod library_tests;

pub use blur_effect::BlurEffect;
pub use custom_effect::CustomEffectClass;
pub use drop_shadow_effect::{DropShadowDirectionEffect, DropShadowEffect, DropShadowEffectBase};
pub use effect::Effect;
pub use effect_input::{EffectHostContext, IEffectInputHandler};
pub use i_blur_effect::{IBlurEffect, ImmutableBlurEffect};
pub use i_drop_shadow_effect::{
    IDirectionDropShadowEffect, IDropShadowEffect, ImmutableDropShadowDirectionEffect, ImmutableDropShadowEffect,
};
pub use i_effect::{IEffect, IImmutableEffect, IMutableEffect};
