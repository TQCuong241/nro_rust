SET NAMES utf8mb4;

START TRANSACTION;

UPDATE `item_template`
SET `name` = 'Cải trang Vegate Blue'
WHERE `id` = 1763 AND `name` = 'Cải trang Cadit Blue';

UPDATE `item_template`
SET `description` = REPLACE(`description`, 'Cadit Blue', 'Vegate Blue')
WHERE `id` = 1764 AND `description` LIKE '%Cadit Blue%';

COMMIT;
