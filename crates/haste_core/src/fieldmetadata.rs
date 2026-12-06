use crate::fielddecoder::{FieldDecoder, FieldDecoderConstructionError};
use crate::flattenedserializers::FlattenedSerializerField;
use crate::vartype;

#[derive(thiserror::Error, Debug)]
pub enum FieldMetadataError {
    #[error(transparent)]
    VarTypeParserError(#[from] vartype::ParserError),
    #[error(transparent)]
    FieldDecoderConstructionError(#[from] FieldDecoderConstructionError),
    #[error("unknown array length ident: {0}")]
    UnknownArrayLengthIdent(String),
    #[error("invalid array length num: {0}")]
    InvalidArrayLengthInt(i64),
    #[error("given template had to have args: {0}")]
    UnexpectedlyEmptyTemplate(String),
}

// NOTE: Clone is derived because FlattenedSerializerField needs to be clonable.
#[derive(Debug, Clone)]
pub(crate) enum FieldSpecialDescriptor {
    FixedArray {
        length: usize,
    },

    /// this variant differs from [`FieldSpecialDescriptor::DynamicSerializerArray`] in that it can
    /// contain primitive values (e.g., u8, bool) and more complex types (e.g., Vector4D, Vector),
    /// but it can not contain other serializers.
    ///
    /// example entity fields:
    /// ```txt
    /// m_PathNodes_Position: CNetworkUtlVectorBase< Vector > = 2
    /// m_PathNodes_Position.0: Vector = [0.0, 0.0, 0.0]
    /// m_PathNodes_Position.1: Vector = [-736.0029, 596.5974, 384.0]
    /// ```
    DynamicArray {
        /// decoder for the items of the dynamic array.
        ///
        /// decoder must be capable of decoding the type specified in the array's generic argument.
        /// for example, if the var type is `CNetworkUtlVectorBase< Vector >`, the decoder must be
        /// able to decode `Vector` values.
        decoder: FieldDecoder,
    },

    /// represents a dynamic array of fields that must be deserialized by the serializer specified
    /// by `field_serializer_name`.
    ///
    /// this variant differs from [`FieldSpecialDescriptor::DynamicArray`] in that it houses other
    /// serializers.
    ///
    /// example entity fields:
    /// ```txt
    /// m_vecStatViewerModifierValues: CUtlVectorEmbeddedNetworkVar< StatViewerModifierValues_t > = 2
    /// m_vecStatViewerModifierValues.0.m_SourceModifierID: CUtlStringToken = 1058891786
    /// m_vecStatViewerModifierValues.0.m_eValType: EModifierValue = 11
    /// m_vecStatViewerModifierValues.0.m_flValue: float32 = 3.0
    /// m_vecStatViewerModifierValues.1.m_SourceModifierID: CUtlStringToken = 2201601853
    /// m_vecStatViewerModifierValues.1.m_eValType: EModifierValue = 161
    /// m_vecStatViewerModifierValues.1.m_flValue: float32 = 2.0
    /// ```
    DynamicSerializerArray,

    // TODO: make use of the poiter special type (atm it's useless; but it's
    // supposed to be used to determine whether a new "entity" must be created
    // (and deserialized value of the pointer field (/bool) must not be
    // stored)).
    Pointer,
}

impl FieldSpecialDescriptor {
    #[inline(always)]
    pub(crate) fn is_dynamic_array(&self) -> bool {
        matches!(
            self,
            Self::DynamicArray { .. } | Self::DynamicSerializerArray
        )
    }
}

#[derive(Debug, Clone)]
pub(crate) struct FieldMetadata {
    pub(crate) special_descriptor: Option<FieldSpecialDescriptor>,
    pub(crate) decoder: FieldDecoder,
}

impl Default for FieldMetadata {
    #[inline]
    fn default() -> Self {
        Self {
            special_descriptor: None,
            decoder: FieldDecoder::default(),
        }
    }
}

struct ItemContext<'a> {
    field: &'a FlattenedSerializerField,
    var_type: &'a str,
    items: &'a [vartype::Item],
    item_indices: &'a [vartype::ItemIndex],
}

#[inline]
fn visit_ident(ident: &str, ctx: &ItemContext<'_>) -> Result<FieldMetadata, FieldMetadataError> {
    macro_rules! non_special {
        ($decoder:expr) => {
            Ok(FieldMetadata {
                special_descriptor: None,
                decoder: $decoder,
            })
        };
    }

    macro_rules! pointer {
        () => {
            Ok(FieldMetadata {
                special_descriptor: Some(FieldSpecialDescriptor::Pointer),
                decoder: FieldDecoder::new_bool(),
            })
        };
    }

    match ident {
        // primitives
        "int8" => non_special!(FieldDecoder::new_i64(ctx.field)),
        "int16" => non_special!(FieldDecoder::new_i64(ctx.field)),
        "int32" => non_special!(FieldDecoder::new_i64(ctx.field)),
        "int64" => non_special!(FieldDecoder::new_i64(ctx.field)),
        "bool" => non_special!(FieldDecoder::new_bool()),
        "float32" => non_special!(FieldDecoder::new_f32(ctx.field)?),

        // pointers (?)
        // https://github.com/SteamDatabase/GameTracking-Deadlock/blob/master/game/core/tools/demoinfo2/demoinfo2.txt#L130
        "CBodyComponentDCGBaseAnimating" => pointer!(),
        "CBodyComponentBaseAnimating" => pointer!(),
        "CBodyComponentBaseAnimatingOverlay" => pointer!(),
        "CBodyComponentBaseModelEntity" => pointer!(),
        "CBodyComponent" => pointer!(),
        "CBodyComponentSkeletonInstance" => pointer!(),
        "CBodyComponentPoint" => pointer!(),
        "CLightComponent" => pointer!(),
        "CRenderComponent" => pointer!(),
        // https://github.com/SteamDatabase/GameTracking-Deadlock/blob/1e09d0e1289914e776b8d5783834478782a67468/game/core/pak01_dir/scripts/replay_compatability_settings.txt#L56
        "C_BodyComponentBaseAnimating" => pointer!(),
        "C_BodyComponentBaseAnimatingOverlay" => pointer!(),
        "CPhysicsComponent" => pointer!(),

        // other custom types
        "CUtlSymbolLarge" => non_special!(FieldDecoder::new_string()),
        "CUtlString" => non_special!(FieldDecoder::new_string()),
        // public/mathlib/vector.h
        "QAngle" => non_special!(FieldDecoder::new_qangle(ctx.field)),
        // NOTE: not all quantized floats are actually quantized (if bit_count is 0 or 32 it's
        // not!) F32Decoder will determine which kind of f32 decoder to use.
        "CNetworkedQuantizedFloat" => non_special!(FieldDecoder::new_f32(ctx.field)?),
        "GameTime_t" => non_special!(FieldDecoder::new_f32(ctx.field)?),
        // public/mathlib/vector.h
        "Vector" => non_special!(FieldDecoder::new_vector3(ctx.field)?),
        // QUOTE:
        // > this is a hack for now since VectorWS curently derives or shares the same
        // > memory layout as Vector.  Once we build a more shippable version of VectorWS
        // > we will need to add in some code to know how to convert old replay Vector to
        // > VectorWS etc.  ywb 8/15/2025
        // - https://github.com/SteamDatabase/GameTracking-Deadlock/blob/429d362a65725f0f068606a33efae46ddb3b315a/game/core/pak01_dir/scripts/replay_compatability_settings.txt#L36
        "VectorWS" => non_special!(FieldDecoder::new_vector3(ctx.field)?),
        // public/mathlib/vector2d.h
        "Vector2D" => non_special!(FieldDecoder::new_vector2(ctx.field)?),
        // public/mathlib/vector4d.h
        "Vector4D" => non_special!(FieldDecoder::new_vector4(ctx.field)?),

        // exceptional specials xd
        "m_SpeechBubbles" => Ok(FieldMetadata {
            special_descriptor: Some(FieldSpecialDescriptor::DynamicSerializerArray),
            decoder: FieldDecoder::new_u64_varint(),
        }),
        // https://github.com/SteamDatabase/GameTracking-CS2/blob/6b3bf6ad44266e3ee4440a0b9b2fee1268812840/game/core/tools/demoinfo2/demoinfo2.txt#L155C83-L155C111
        "DOTA_CombatLogQueryProgress" => Ok(FieldMetadata {
            special_descriptor: Some(FieldSpecialDescriptor::DynamicSerializerArray),
            decoder: FieldDecoder::new_u64_varint(),
        }),
        // NOTE: this is from report in https://github.com/blukai/haste/issues/13.
        "CUtlBinaryBlock" => non_special!(FieldDecoder::new_binary_block()),

        // default
        _ => non_special!(FieldDecoder::new_u64(ctx.field)),
    }
}

#[inline]
fn visit_template(
    base_i: vartype::ItemIndex,
    args_ir: vartype::ItemRange,
    ctx: &ItemContext<'_>,
) -> Result<FieldMetadata, FieldMetadataError> {
    let base = ctx.items[vartype::big_item_index(base_i)];
    let vartype::ItemKind::Ident = base.kind else {
        unreachable!();
    };
    let ident = &ctx.var_type[base.span.to_index_range()];

    if matches!(
        ident,
        "CNetworkUtlVectorBase" | "CUtlVectorEmbeddedNetworkVar" | "CUtlVector"
    ) {
        if ctx.field.field_serializer_name.is_some() {
            return Ok(FieldMetadata {
                special_descriptor: Some(FieldSpecialDescriptor::DynamicSerializerArray),
                decoder: FieldDecoder::new_u64_varint(),
            });
        }

        // NOTE: there are templats like
        //   CNetworkUtlVectorBase< CNetworkUtlVectorBase< EEvent, NetworkVar_m_vecActiveEvents , -1, int > >
        //   we don't seem to care about rest args but first.
        //
        //   see see https://github.com/blukai/haste/issues/15.
        let [arg, ..] = ctx.item_indices[args_ir.to_index_range()] else {
            return Err(FieldMetadataError::UnexpectedlyEmptyTemplate(
                ident.to_string(),
            ));
        };
        return visit_any(arg, ctx).map(|field_metadata| FieldMetadata {
            special_descriptor: Some(FieldSpecialDescriptor::DynamicArray {
                decoder: field_metadata.decoder,
            }),
            decoder: FieldDecoder::new_u64_varint(),
        });
    }

    visit_ident(ident, ctx)
}

#[inline]
fn visit_array(
    base_i: vartype::ItemIndex,
    len_i: vartype::ItemIndex,
    ctx: &ItemContext<'_>,
) -> Result<FieldMetadata, FieldMetadataError> {
    let base = ctx.items[vartype::big_item_index(base_i)];
    let len = ctx.items[vartype::big_item_index(len_i)];

    if let vartype::ItemKind::Ident = base.kind {
        let ident = &ctx.var_type[base.span.to_index_range()];
        if ident == "char" {
            return Ok(FieldMetadata {
                special_descriptor: None,
                decoder: FieldDecoder::new_string(),
            });
        }
    }

    let length = match len.kind {
        vartype::ItemKind::Ident => {
            let ident = &ctx.var_type[base.span.to_index_range()];
            match ident {
                // NOTE: it seems like this was changed from array to vec, see
                // https://github.com/SteamDatabase/GameTracking-CS2/blob/6b3bf6ad44266e3ee4440a0b9b2fee1268812840/game/core/tools/demoinfo2/demoinfo2.txt#L160
                // TODO: test ability draft game
                "MAX_ABILITY_DRAFT_ABILITIES" => Ok(48),
                "DOTA_ABILITY_DRAFT_HEROES_PER_GAME" => Ok(10),
                _ => Err(FieldMetadataError::UnknownArrayLengthIdent(
                    ident.to_owned(),
                )),
            }
        }
        vartype::ItemKind::LitInt(int) => {
            usize::try_from(int).map_err(|_| FieldMetadataError::InvalidArrayLengthInt(int))
        }
        _ => unreachable!(),
    }?;

    visit_any(base_i, ctx).map(|field_metadata| FieldMetadata {
        special_descriptor: Some(FieldSpecialDescriptor::FixedArray { length }),
        decoder: field_metadata.decoder,
    })
}

#[inline]
fn visit_pointer(_ctx: &ItemContext<'_>) -> Result<FieldMetadata, FieldMetadataError> {
    Ok(FieldMetadata {
        special_descriptor: Some(FieldSpecialDescriptor::Pointer),
        decoder: FieldDecoder::new_bool(),
    })
}

#[inline]
fn visit_path(
    segments_ir: vartype::ItemRange,
    ctx: &ItemContext<'_>,
) -> Result<FieldMetadata, FieldMetadataError> {
    match segments_ir {
        _ => Ok(FieldMetadata {
            special_descriptor: None,
            decoder: FieldDecoder::new_u64(ctx.field),
        }),
    }
}

#[inline]
fn visit_any(
    item_i: vartype::ItemIndex,
    ctx: &ItemContext<'_>,
) -> Result<FieldMetadata, FieldMetadataError> {
    let item = ctx.items[vartype::big_item_index(item_i)];
    match item.kind {
        vartype::ItemKind::Ident => {
            let ident = &ctx.var_type[item.span.to_index_range()];
            visit_ident(ident, ctx)
        }
        vartype::ItemKind::LitInt(_) => unreachable!(),
        vartype::ItemKind::Template { base, args } => visit_template(base, args, ctx),
        vartype::ItemKind::Array { base, len } => visit_array(base, len, ctx),
        vartype::ItemKind::Pointer(_) => visit_pointer(ctx),
        vartype::ItemKind::Path(segments) => visit_path(segments, ctx),
    }
}

pub(crate) fn get_field_metadata(
    field: &FlattenedSerializerField,
    var_type: &str,
    items: &mut Vec<vartype::Item>,
    item_indices: &mut Vec<vartype::ItemIndex>,
) -> Result<FieldMetadata, FieldMetadataError> {
    let item = vartype::parse(var_type, items, item_indices)?;
    let ctx = ItemContext {
        field,
        var_type,
        items,
        item_indices,
    };
    visit_any(item, &ctx)
}
