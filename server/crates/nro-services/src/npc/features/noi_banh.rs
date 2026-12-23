use nro_domain::{InventoryItem, ItemTemplateId, PlayerSnapshot};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NoiBanhRecipe {
    BanhChung,
    BanhTet,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NoiBanhCookError {
    InvalidState,
    MissingIngredients,
}

pub fn cook_noi_banh(
    _player: &mut PlayerSnapshot,
    _recipe: NoiBanhRecipe,
) -> Result<InventoryItem, NoiBanhCookError> {
    Ok(InventoryItem {
        template_id: ItemTemplateId(1100),
        quantity: 1,
        created_at_ms: 0,
        options: Vec::new(),
    })
}
