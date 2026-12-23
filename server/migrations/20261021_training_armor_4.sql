SET NAMES utf8mb4;

START TRANSACTION;

INSERT INTO `item_template` (`id`,`type`,`gender`,`name`,`description`,`level`,`icon_id`,`part`,`is_up_to_up`,`power_require`,`gold`,`gem`,`head`,`body`,`leg`,`is_up_to_up_over_99`,`can_trade`,`comment`) VALUES
(1799,32,3,'Giáp tập luyện cấp 4','Khi mặc vào giảm 40% sức đánh; tích thời gian khi chiến đấu. Khi cởi ra tăng 40% sức đánh trong thời gian đã tích.',1,4431,-1,0,150000000,0,0,-1,-1,-1,0,1,'');

UPDATE `tab_shop` SET `items`=JSON_ARRAY_APPEND(`items`,'$',JSON_EXTRACT('{"temp_id":1799,"cost":2000000000,"type_sell":0,"item_spec":0,"is_new":true,"is_sell":true,"options":[{"id":9,"param":0}]}','$')) WHERE `id`=25 AND `shop_id`=9 AND JSON_CONTAINS(`items`,JSON_OBJECT('temp_id',1799,'type_sell',0))=0;

UPDATE `tab_shop` SET `items`=JSON_ARRAY_APPEND(`items`,'$',JSON_EXTRACT('{"temp_id":1799,"cost":10000,"type_sell":1,"item_spec":0,"is_new":true,"is_sell":true,"options":[{"id":9,"param":0}]}','$')) WHERE `id`=25 AND `shop_id`=9 AND JSON_CONTAINS(`items`,JSON_OBJECT('temp_id',1799,'type_sell',1))=0;

COMMIT;
