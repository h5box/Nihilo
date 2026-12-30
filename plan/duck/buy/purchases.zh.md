# 做一只鸭子要买什么

一只鸭子要买的全部东西。价格是 2026 年 12 月 26 日看到的，美元，不含运费和税。同样的内容，加上型号、网址、以及我们的文件里哪一处需要它，在 [purchases.csv](purchases.csv)。螺丝和[带图的装配步骤](../inside/README.md)里用的一颗不差：那一页的“全部螺丝”又数了一遍。
这只鸭子还没有人做过。下面的东西一样也没有买过，没有拿在手里试过。

“把握”这一栏：**看过资料**，说明书或商店网页写了关键的尺寸，看过了；**普通的就行**，同类的随便哪种都可以；**到货先量**，没有人试过合不合适，收到以后先量。
这些商店大多在美国，因为它们允许程序看网页。在国内买，看尺寸，不要看牌子。国内的价格没有查。

## 下单以前先看这几条

1. **主板：可以订了**（12 月 27 日夜里，长检查里的 674 次攻击都过了）。工厂文件和一步一步的说明是同一次运行做出来的，要一起用。12 月 26 日夜里以前，板上五个舵机插座的负极和数据是反的；文件现在已经改对了，**比那天夜里更早的工厂文件，不能拿去订。**
   板子到了，插舵机以前，照[主板的说明](../../../examples/duck/board/HANDOVER.md)，用万用表量五个插座和线。
2. **舵机：要 12 伏的。** 型号 STS3215-C018，商店里叫 ST3215，30 公斤·厘米。7.4 伏的那种外形一样，最多只能接 8.4 伏，不能用。
3. **电池：拿尺子量。** 放电池的托架是 72×58×22 毫米，电池连外皮和线不能比这个大。要三节串联，自己带保护，电流超过 15 安才断开，插头是 XT30 母头（触点包在里面的那种）。
   下面这一种，长和宽跟托架正好一样。它没有插头，要自己焊：先焊好一根，包好，再焊另一根，两根线头不能同时露在外面。
   搜到的别的电池，没有一种尺寸和电流都合适：一种 4 安就断；一种 68×55×18 毫米，是圆插头，能过多少安不知道（这两种没有打开网页看）。锂电池很难寄。把上面的数字给附近的卖家看就行。
4. **小电脑（树莓派 Zero 2 WH，带排针）缺货。** 那一天看了三家都没有；其中一家说 2027 年 3 月 1 日才到。最好先找它。买到不带排针的也行，请人焊上 2×20 的排针。
5. **舵机线：要直通的。** 两头的插头都是 5264-3P，脚距 2.5 毫米。一头斜角边上的那只脚，要接到另一头斜角边上的那只脚。
   怎么看：把线放平，不要扭。**一个插头看得见三个小方孔，另一个插头看到的是有棱的背面，这就对了**，[舵机厂家的图](https://akizukidenshi.com/goodsaffix/STS3215-C018.pdf)（第 8 页）上也是这样。
   **两个插头看到的是同一面，就是反的：数据会接到负极，不能用。** 商品名里的“同向”“反向”说不清楚，不要只看这两个字。
   最简单：拿一根舵机盒子里的线来比（它是舵机接舵机用的，一定是直通的），放在一起，两头的样子要一样。最可靠的是用万用表量：从斜角边的脚，到另一头斜角边的脚，表要响。
   一共十四根。十根在舵机盒子里，每根 15 厘米。两根 30 厘米的，接左右髋关节的转向舵机（要 23 厘米）。33 和 37 厘米的没有找到：拿两根 90 厘米的，中间剪掉一段，再焊起来，每根线各套一段热缩管。
   这几根长线，网页没有写是不是直通，三根线又全是黑的：先量，做好记号。反的也能救：把外面两根线对调，在焊的地方对调，或者在一个插头里对调。
   想自己压端子也可以：胶壳 [Molex 50-37-5033](https://www.digikey.com/en/products/detail/molex/0050375033/WM18874-ND/280419)（0.14 美元），每头三个端子 08-70-1040（每个 0.23 美元），还要一把 22 到 28 AWG 的压线钳，价格没有查。
6. **M3×5 螺丝的头。** 髋关节和膝关节有 32 颗，头上面只有 1.74 到 1.94 毫米的空。半圆头（ISO 7380）高 1.65，放得下，但是只多一点点。杯头高 3，普通盘头高 2.3，都会顶住。
   头部的 M3×4 正好相反，要头小的（5.5 毫米的杯头），因为那里的孔只有 5.4；头部前面的两颗 M3×8 也一样。

## 清单

### 舵机

| 东西 | 要几个 | 一份多少 | 买几份 | 美元 | 在哪看到 | 把握 |
|---|---|---|---|---|---|---|
| 总线舵机 STS3215-C018，12 伏，两头都有圆盘 | 14 | 1 | 14 | 288.82 | [Waveshare](https://www.waveshare.com/st3215-servo.htm?sku=22414) | 看过资料 |
| 舵机调试板（USB），给每个舵机设编号 | 1 | 1 | 1 | 4.99 | [Waveshare](https://www.waveshare.com/bus-servo-adapter-a.htm) | 看过资料 |
| **合计** | | | | **293.81** | | |

### 电池和充电

| 东西 | 要几个 | 一份多少 | 买几份 | 美元 | 在哪看到 | 把握 |
|---|---|---|---|---|---|---|
| 电池组：三节 18650 串联，带保护板，72×58×21 毫米 | 1 | 1 | 1 | 26.99 | [Liion Wholesale](https://liionwholesale.com/products/3s1p-3-7v-3500mah-18650-battery-with-wires-and-connector-lg-mj1-cell-inside) | 看过资料 |
| 充电器 12.6 伏 2 安，圆插头 5.5×2.1 | 1 | 1 | 1 | 6.99 | [Waveshare](https://www.waveshare.com/psu-12.6v2a-5.5-2.1-eu.htm) | 看过资料 |
| XT30 延长线，20 厘米，16AWG | 1 | 1 | 1 | 7.99 | [ProModeler](https://www.promodeler.com/PDR330) | 看过资料 |
| XT30 母头，焊在电池的线上 | 1 | 3 | 1 | 3.99 | [ProModeler](https://www.promodeler.com/PDR330) | 普通的就行 |
| 魔术贴扎带，宽 20，长 250 毫米 | 1 | 1 | 1 | 2.99 | [Pyrodrone](https://pyrodrone.com/products/pyrodrone-kevlar-battery-strap-w-woven-rubber-grip-metal-buckle-250x20mm) | 看过资料 |
| 面板安装的充电插座 5.5×2.1，带螺母 | 1 | 1 | 1 | 4.81 | [Digi-Key](https://www.digikey.com/en/products/detail/tensility-international-corp/54-00151/9829987) | **到货先量** |
| 圆插头 5.5×2.1，自己焊 | 1 | 1 | 1 | 1.25 | [SparkFun](https://www.sparkfun.com/products/11476) | 看过资料 |
| 电线 0.75 平方毫米，红黑各 0.3 米 | 1 | - | - | - | - | 普通的就行 |
| **合计** | | | | **55.01** | | |

### 主板和电脑

| 东西 | 要几个 | 一份多少 | 买几份 | 美元 | 在哪看到 | 把握 |
|---|---|---|---|---|---|---|
| 鸭子的主板，工厂定做 | 1 | 5 | 1 | 206.15 | - | **到货先量** |
| 树莓派 Zero 2 WH（带排针） | 1 | 1 | 1 | 18.00 | [Digi-Key](https://www.digikey.com/en/products/detail/raspberry-pi/SC0721/24627135) | 看过资料 |
| microSD 卡 32 GB | 1 | 1 | 1 | 19.95 | [PiShop.us](https://www.pishop.us/product/raspberry-pi-sd-card-32gb/) | 普通的就行 |
| 40 孔排母，高 8.5 毫米，插树莓派 | 1 | 1 | 1 | 1.50 | [Adafruit](https://www.adafruit.com/product/2222) | 看过资料 |
| M2.5 铜柱（铝柱），高 11，螺杆 4 毫米 | 2 | 4 | 1 | 3.29 | [Pololu](https://www.pololu.com/product/2713) | 看过资料 |
| M2.5 螺母 | 2 | 25 | 1 | 2.97 | [Pololu](https://www.pololu.com/product/1967) | 普通的就行 |
| M2.5×6 螺丝 | 2 | 25 | 1 | 1.85 | [Pololu](https://www.pololu.com/product/1968) | 普通的就行 |
| ST-LINK/V2，给主板写程序 | 1 | 1 | 1 | 25.65 | [Digi-Key](https://www.digikey.com/en/products/detail/stmicroelectronics/ST-LINK-V2/2214535) | 看过资料 |
| 杜邦线（母头，2.54 毫米）5 根，接 ST-LINK | 5 | - | - | - | - | 普通的就行 |
| **合计** | | | | **279.36** | | |

### 线

| 东西 | 要几个 | 一份多少 | 买几份 | 美元 | 在哪看到 | 把握 |
|---|---|---|---|---|---|---|
| 舵机线 5264-3P，15 厘米 | 10 | 1 | 10 | 0.00 | [舵机盒子里](https://akizukidenshi.com/goodsaffix/STS3215-C018.pdf) | 看过资料 |
| 舵机线 5264-3P，30 厘米 3 根和 90 厘米 3 根 | 4 | 6 | 1 | 2.99 | [Waveshare](https://www.waveshare.com/sr-cable-5264-3pin.htm?sku=34322) | **到货先量** |
| PH2.0-2P 单头线，20 厘米，接喇叭 | 1 | 1 | 1 | 1.06 | [Keszoox](https://keszoox.com/products/jst-ph-2-0mm-2pin-cable) | 看过资料 |
| XH2.54-2P 单头线，30 厘米，接按钮 | 1 | 1 | 1 | 1.82 | [Keszoox](https://keszoox.com/products/jst-xh-2-54mm-2-pin-cable-provided-custom-jst-cable) | 看过资料 |
| 焊锡，热缩管（2 和 4 毫米） | 1 | - | - | - | - | 普通的就行 |
| **合计** | | | | **5.87** | | |

### 轴承和螺丝

| 东西 | 要几个 | 一份多少 | 买几份 | 美元 | 在哪看到 | 把握 |
|---|---|---|---|---|---|---|
| 轴承 6804-2RS，20×32×7 | 3 | 1 | 3 | 23.31 | [VXB](https://vxb.com/products/6804-2rs-bearing-20x32x7-sealed-20mm-bore) | 看过资料 |
| 热熔铜螺母 M3，长 5.7 | 41 | 100 | 1 | 10.99 | [Prusa](https://www.prusa3d.com/product/heat-set-inserts-m3-standard-100-pcs/) | 看过资料 |
| M3×4 杯头内六角（ISO 4762） | 28 | 100 | 1 | 9.79 | [Harfington](https://www.harfington.com/products/p-1102186) | **到货先量** |
| M3×5 半圆头内六角（ISO 7380） | 56 | 20 | 3 | 3.18 | [Bambu Lab](https://us.store.bambulab.com/products/m3-button-head-cap-machine-screws-bhcs) | **到货先量** |
| M3×6 半圆头内六角（ISO 7380） | 20 | 20 | 2 | 2.12 | [Bambu Lab](https://us.store.bambulab.com/products/m3-button-head-cap-machine-screws-bhcs) | 普通的就行 |
| M3×8 半圆头内六角（ISO 7380） | 13 | 20 | 1 | 1.06 | [Bambu Lab](https://us.store.bambulab.com/products/m3-button-head-cap-machine-screws-bhcs) | 普通的就行 |
| M3×8 杯头内六角（ISO 4762），头部前面用 | 2 | - | - | - | - | 普通的就行 |
| M3×10 半圆头内六角（ISO 7380） | 2 | 20 | 1 | 1.08 | [Bambu Lab](https://us.store.bambulab.com/products/m3-button-head-cap-machine-screws-bhcs) | 普通的就行 |
| M3×12 半圆头内六角（ISO 7380） | 4 | 20 | 1 | 1.09 | [Bambu Lab](https://us.store.bambulab.com/products/m3-button-head-cap-machine-screws-bhcs) | 普通的就行 |
| M3×6 沉头内六角（ISO 10642） | 16 | 20 | 1 | 1.17 | [Bambu Lab](https://us.store.bambulab.com/products/m3-flat-head-cap-machine-screws-fhcs) | 看过资料 |
| M3×10 沉头内六角（ISO 10642） | 8 | 20 | 1 | 1.18 | [Bambu Lab](https://us.store.bambulab.com/products/m3-flat-head-cap-machine-screws-fhcs) | 普通的就行 |
| M2×6 圆头自攻（PA2×6） | 66 | 100 | 1 | 5.82 | [Harfington](https://www.harfington.com/products/p-1799693) | **到货先量** |
| M2×5 圆头自攻（PA2×5） | 2 | 50 | 1 | 6.64 | [Harfington](https://www.harfington.com/products/p-1046683) | 看过资料 |
| M2×10 圆头自攻（PA2×10） | 4 | 100 | 1 | - | [TPOHH](https://tpohh.com/products/m2-pan-head-phillips-stainless-steel-18-8-a2-black-coated-self-tapping-screws.html) | **到货先量** |
| M2×12 圆头自攻（PA2×12） | 6 | 100 | 1 | - | [TPOHH](https://tpohh.com/products/m2-pan-head-phillips-stainless-steel-18-8-a2-black-coated-self-tapping-screws.html) | **到货先量** |
| M2×14 圆头自攻（PA2×14） | 2 | 100 | 1 | - | [TPOHH](https://tpohh.com/products/m2-pan-head-phillips-stainless-steel-18-8-a2-black-coated-self-tapping-screws.html) | **到货先量** |
| 2.2×6.5 沉头自攻（KA2.2×6.5） | 10 | 100 | 1 | 7.26 | [Harfington](https://www.harfington.com/products/p-1106206) | 看过资料 |
| M2×4 沉头自攻（KA2×4） | 2 | - | - | - | - | 普通的就行 |
| M2×3 沉头自攻（KA2×3） | 2 | - | - | - | - | 普通的就行 |
| **合计** | | | | **74.69** | | |

### 声音和按钮

| 东西 | 要几个 | 一份多少 | 买几份 | 美元 | 在哪看到 | 把握 |
|---|---|---|---|---|---|---|
| 喇叭，直径 40，厚 5 毫米，8 欧 2 瓦 | 1 | 1 | 1 | 4.94 | [Digi-Key](https://www.digikey.com/en/products/detail/pui-audio-inc/AS04008MR-2-LWC80/29263743) | 看过资料 |
| 圆按钮，开孔 12 毫米，按下接通，松开断开 | 1 | 1 | 1 | 2.52 | [Digi-Key](https://www.digikey.com/en/products/detail/same-sky-formerly-cui-devices/PB4-M-BK-D-67/28949222) | 看过资料 |
| 快干胶（502 一类） | 1 | - | - | - | - | 普通的就行 |
| **合计** | | | | **7.46** | | |

### 打印材料

| 东西 | 要几个 | 一份多少 | 买几份 | 美元 | 在哪看到 | 把握 |
|---|---|---|---|---|---|---|
| PLA 暖白，公斤 | 0.727 | 1 | 1 | 17.99 | [Polymaker](https://shop.polymaker.com/products/matte-pla) | 普通的就行 |
| PLA 炭黑，公斤 | 0.571 | 1 | 1 | 18.99 | [Polymaker](https://shop.polymaker.com/products/matte-pla) | 普通的就行 |
| PLA 橙，公斤 | 0.135 | 1 | 1 | 19.99 | [Polymaker](https://shop.polymaker.com/products/matte-pla) | 普通的就行 |
| TPU 95A 黑，公斤 | 0.022 | 0.75 | 1 | 29.99 | [Polymaker](https://shop.polymaker.com/products/polyflex-tpu95) | 看过资料 |
| TPU 95A 橙，公斤 | 0.007 | 0.75 | 1 | 29.99 | [Polymaker](https://shop.polymaker.com/products/polyflex-tpu95) | 看过资料 |
| **合计** | | | | **116.95** | | |

## 一共多少钱

| | 美元 |
|---|---|
| **全部，按能买到的最小包装算，主板五块** | **833.15** |
| 主板只算一块 | 668.23 |
| 其中舵机、电池、充电器（`examples/duck/board/wish.txt` 里写着已经买了） | 322.80 |
| 其中两样是工具，可以借：舵机调试板、ST-LINK | 30.64 |

没有算进去的，因为没有查到价格：M3×8 杯头，M2×10、M2×12 和 M2×14（一种长度一百颗，3.88 到 9.99 美元，网页没有写哪种多少钱），M2×3 和 M2×4 沉头，电线，焊锡，热缩管，胶。
小电脑和存储卡算进去了，但是写着那个价格的商店已经卖完。

**会剩下：** XT30 插头（对）：2；主板：4；M2.5 铜柱：2；M2.5 螺母：23；M2.5×6 螺丝：23；长舵机线：2；热熔螺母：59；M3×4：72；M3×5：4；M3×6：20；M3×8：7；M3×10：18；M3×12：16；M3×6 沉头：4；M3×10 沉头：12；M2×6：34；M2×5：48；M2×10：96；M2×12：94；M2×14：98；2.2×6.5 沉头：90。打印材料剩下：暖白 0.3 公斤，炭黑 0.4，橙 0.9，两种 TPU 几乎全剩。
装外壳的时候，骨架上的 12 颗 M2×6 和 8 颗 M3×6 要拆下来，换成外壳的长螺丝；步骤里画成红色。
每个舵机的盒子里还有大约九颗 M3 和七颗小自攻螺丝，长度网页上没有写。量一下：小的如果是 6 毫米长，M2×6 就不用买了。

## 要用的工具

- 3D 打印机：平台 220×220 毫米，能打 190 毫米高（最大的件 195×195，最高的 187），能打 TPU
- 电烙铁（压热熔螺母也用它），剪线钳，剥线钳，小锉刀，镊子
- 内六角扳手 2 毫米（M3 半圆头和沉头）和 2.5 毫米（M3×4、M3×8 杯头），要细长的；十字螺丝刀 PH0 和 PH1（M2、2.2、M2.5）
- 卡尺，会响的万用表；电脑，能传数据的 USB-C 线，读卡器；一根 3 到 4 毫米粗的小棍，按 LEVEL 用
- [走第一步](../first/README.zh.md)要用的：尺子，笔，一本又厚又平的书，水平尺（或者带水平仪的手机），还有一个垫在鸭子肚子下面的东西，最宽 7 厘米，至少 20 厘米高
- 第一块板子，请懂电子的人用：电流表，示波器（见[主板的说明](../../../examples/duck/board/HANDOVER.md)）

## 收到以后先量

- 舵机：上面印的是不是 12 伏；盒子里有哪些螺丝，多长
- 舵机线：每一根长线，是直通的还是反的
- 电池：长、宽、高；电压；哪根线是正极。网页写平常充电用 1.7 安，我们的充电器最多给 2 安：问一下卖家行不行
- 充电器：12.6 伏，正极在里面
- M3×5：头最高 1.7 毫米。M2×6：头最宽 3.8 毫米。M3×4：头能放进孔里
- 充电插座：孔是 12.24 毫米，插座的边只压住 0.6 毫米，看看够不够

## 还不知道的

- 髋和膝那里，螺丝头上面只多 0.1 到 0.3 毫米，打印出来够不够。装外壳以前，每个关节先用手转一转。
- 舵机外壳上的螺丝孔有多深。5 毫米是估计的；M2×10、M2×12 和 M2×14 要进去 2.5 到 4.0 毫米。
- 买来的舵机线里面的铜有多粗。板子是按 0.33 平方毫米（22 AWG）算的。
- 这些商店的自攻螺丝在舵机外壳里咬得牢不牢。厂家只写了规格 PA2.0。
- 国内的价格，国内有没有货：没有查。
