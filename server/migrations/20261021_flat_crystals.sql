SET NAMES utf8mb4;

START TRANSACTION;

INSERT INTO `item_template` (`id`,`type`,`gender`,`name`,`description`,`level`,`icon_id`,`part`,`is_up_to_up`,`power_require`,`gold`,`gem`,`head`,`body`,`leg`,`is_up_to_up_over_99`,`can_trade`,`comment`) VALUES
(1790,30,3,'Sao pha lê đỏ HP','Ép tại Bà Hạt Mít để cộng 2.000 HP vào trang bị. Mỗi viên chiếm 1 lỗ sao thường, không phải chỉ số phần trăm.',1,14778,-1,1,1,0,0,-1,-1,-1,0,1,''),
(1791,30,3,'Sao pha lê xanh KI','Ép tại Bà Hạt Mít để cộng 2.000 KI vào trang bị. Mỗi viên chiếm 1 lỗ sao thường, không phải chỉ số phần trăm.',1,14779,-1,1,1,0,0,-1,-1,-1,0,1,''),
(1792,30,3,'Sao pha lê bảy sắc SD','Ép tại Bà Hạt Mít để cộng 500 sức đánh vào trang bị. Mỗi viên chiếm 1 lỗ sao thường, không phải chỉ số phần trăm.',1,14780,-1,1,1,0,0,-1,-1,-1,0,1,'');

COMMIT;
