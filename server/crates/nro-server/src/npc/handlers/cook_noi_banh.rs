use nro_domain::{InventoryItem, PlayerSnapshot};
use nro_services::npc::noi_banh::{NoiBanhCookError, NoiBanhRecipe, cook_noi_banh};

pub fn cook_recipe(
    player: &mut PlayerSnapshot,
    recipe: NoiBanhRecipe,
) -> Result<InventoryItem, NoiBanhCookError> {
    cook_noi_banh(player, recipe)
}
