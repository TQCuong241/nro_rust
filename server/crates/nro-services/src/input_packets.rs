use crate::ServiceError;
use nro_protocol::{Message, MessageWriter};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(i8)]
pub enum InputFieldKind {
    Numeric = 0,
    Any = 1,
    Password = 2,
}

pub fn encode_input_form<'a>(
    title: &str,
    fields: impl IntoIterator<Item = (&'a str, InputFieldKind)>,
) -> Result<Message, ServiceError> {
    let fields = fields.into_iter().collect::<Vec<_>>();
    let field_count = u8::try_from(fields.len())
        .map_err(|_| ServiceError::InvalidState("input form has too many fields"))?;
    if field_count == 0 {
        return Err(ServiceError::InvalidState("input form has no fields"));
    }
    let mut writer = MessageWriter::new();
    writer.write_utf(title)?;
    writer.write_u8(field_count);
    for (label, kind) in fields {
        writer.write_utf(label)?;
        writer.write_i8(kind as i8);
    }
    Ok(writer.into_message(-125))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_java_compatible_giftcode_form() {
        let message = encode_input_form("GiftCode", [("Giftcode", InputFieldKind::Any)]).unwrap();
        assert_eq!(message.command, -125);
        let mut reader = message.reader();
        assert_eq!(reader.read_utf().unwrap(), "GiftCode");
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_utf().unwrap(), "Giftcode");
        assert_eq!(reader.read_i8().unwrap(), 1);
        assert_eq!(reader.remaining(), 0);
    }
}
