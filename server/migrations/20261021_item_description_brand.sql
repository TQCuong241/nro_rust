START TRANSACTION;

UPDATE item_template
SET description = 'Cường Bro'
WHERE BINARY description = BINARY 'NgocRongKrai.Com';

COMMIT;
