#!/usr/bin/env python3
"""Production test of a finished board, for the person at the test station.

    python3 test.py               test boards, one after the other
    python3 test.py --practise    learn it without any hardware
    python3 test.py --check       see whether the station is ready
    python3 test.py --lang zh     中文

It leads through the steps of plan.json, which lies in the same folder, and says
PASS or FAIL. Every board becomes one line of results-*.csv. It needs Python 3.8
or later and nothing else; if pyserial is installed it is used.

Settings are asked for once and kept in station.json:

    "lang"         "en" or "zh"
    "port"         serial port of the USB-serial adapter: COM5, /dev/ttyUSB0. Where the
                   board has a port of its own over USB it is found by itself; this
                   names it if something else comes and goes at the same time. A USB-CAN
                   adapter is a serial port as well, or can0 on Linux
    "flash"        command that writes the firmware; {image} stands for the file:
                   "wlink flash {image}"
    "instruments"  Python file that reads your instruments, see below

Instruments. Without this file you read the meter and type what it shows. With
it the readings come by themselves. The file defines any of these functions; for
those it does not define you are asked. A contact is the name of a probe, "P1",
"P2".., or of a contact in a plug, "J1 VBUS", or of several that are joined, "J1 A + J1 B";
numbers are ohms, farads, volts and amperes.

    def ohms(contact, ground): ...             # float("inf") for an open circuit
    def farads(contact, ground): ...
    def volts(contact, ground): ...
    def drop(plus, minus): ...                 # setting for diodes, float("inf") for none
    def amps(): ...                            # current of the supply
    def power_on(contact, volts, limit): ...   # True if it holds its voltage
    def power_off(): ...

If the board tells something about the air around it, you are asked once what that is.
Whoever cannot measure it presses Enter: the board is then only held against what it may
be anywhere, and the list says "not compared".

Where a number climbs for a while, the function is called again and again until it is time
to read; the last answer counts.

What lies outside the limits is read a second time. If a function fails, or returns
no number, you are asked after all, and told to switch the supply off yourself.

The meter has to measure resistances with less than 0.3 V ("low voltage ohms"):
with more, the chips on the board start to conduct and good boards look bad. To
find out, set it to ohms and hold its leads to those of a second meter that is set
to volts: that one shows the voltage. Without such a meter, feed the contact from
0.2 V through a resistor of 1000 ohms and measure the voltage v at the contact: the
board has 1000 * v / (0.2 - v) ohms.
"""

import argparse
import csv
import datetime
import glob
import hashlib
import json
import locale
import math
import os
import random
import re
import shlex
import struct
import subprocess
import sys
import threading
import time
import unicodedata

FORMAT = 1
OPEN = 1e9
# USB-serial adapters and people add a little to what the board takes.
GRACE_SECONDS = 1.5
# So long the rest of a line may take. An adapter passes it on in pieces.
REST_SECONDS = 0.3
# A computer may take so long until it shows the serial port that a board has over USB. Windows
# takes longest, the first time.
PORT_SECONDS = 15.0

# ---------------------------------------------------------------- words

LANG = 0  # 0 English, 1 Chinese

TEXT = {
    "title": ("Production test of {device} {version}", "{device} {version} 出厂测试"),
    "length": ("{steps} steps, about {seconds:.0f} seconds for a good board.", "共 {steps} 步，合格的板子约需 {seconds:.0f} 秒。"),
    "need": ("On the table you need:", "工位上需要："),
    "need_jig": ("the jig", "测试治具"),
    "need_no_jig": (
        "wires soldered to the contacts, or somebody who holds them: there is no jig for this board, see jig.md",
        "焊在各触点上的导线，或有人手持表笔：这块板没有测试治具，见 jig.md",
    ),
    "need_supply": ("a power supply that gives {volts} and can limit its current to {amps}", "可调到 {volts}、可限流到 {amps} 的直流电源"),
    "need_meter": ("a multimeter", "万用表"),
    "need_plugs": ("a plug with a wire at every contact for each of {plugs}", "下列每个插座各一个插头，每个触点都引出一根线：{plugs}"),
    "need_diodes": ("a meter with a setting for diodes", "带二极管档的万用表"),
    "need_low_ohms": (
        "a multimeter that measures ohms with less than 0.3 V (test.py --help tells how to find out)",
        "电阻档测试电压低于 0.3 V 的万用表（确认方法见 test.py --help）",
    ),
    "need_serial": ("a USB-serial adapter ({baud} baud)", "USB 转串口线（{baud} 波特）"),
    "need_pair": (
        "a USB adapter for RS-485 ({baud} baud) that switches between talking and listening by itself",
        "USB 转 RS-485 转换器（{baud} 波特，自动收发切换）",
    ),
    "need_can": (
        "a USB-CAN adapter for {rates} that is a serial port with the commands of slcan, such as a CANable 2.0{linux}",
        "USB 转 CAN 适配器（{rates}），表现为串口并使用 slcan 命令，例如 CANable 2.0{linux}",
    ),
    "need_can_linux": (", or one that Linux shows as a network such as can0", "；或在 Linux 上显示为 can0 之类网络接口的适配器"),
    "can_rate": ("{rate} bit/s", "{rate} bit/s"),
    "can_rates": ("CAN FD, {rate} bit/s and {fast} bit/s for the data", "CAN FD，{rate} bit/s，数据段 {fast} bit/s"),
    "need_serial_volts": ("a USB-serial adapter for {volts} ({baud} baud)", "{volts} 电平的 USB 转串口线（{baud} 波特）"),
    "need_cable": (
        "a USB cable for data whose 5 V wire (red) is cut: the jig feeds the board, not the computer",
        "一根剪断了 5 V 线（红线）的 USB 数据线：板子由治具供电，不由电脑供电",
    ),
    "need_tool": ("the programming tool", "烧录器"),
    "need_hot": ("a hair dryer", "电吹风"),
    "need_around": (
        "something that measures the {what} to within {within} (without it a sensor that is far off passes)",
        "能测{what}的仪表，误差不超过 {within}（没有的话，偏差很大的传感器也会通过）",
    ),
    "ask_around": ("What is the {what}{unit}? {within} more or less do not matter. ", "{what}是多少{unit}？相差 {within} 以内没有关系。"),
    "around_skip": ("(Enter if you cannot measure it): ", "（没法测就直接回车）："),
    "around_same": ("(Enter if it still is {now}): ", "（仍是 {now} 就直接回车）："),
    "around_none": (
        "Not compared, then: a sensor that is far off may pass. The list says so.",
        "那就不作对照：偏差很大的传感器也可能通过。记录里会写明。",
    ),
    "around_outside": ("You typed {value}, and this test holds for {range} only.", "您输入的是 {value}，而本测试只适用于 {range}。"),
    "around_changed": (
        "{name} is {value}; with {around} beside the jig good is {range}. Has that changed? Measure once more.",
        "{name} 为 {value}；治具旁为 {around} 时，正常范围是 {range}。环境是不是变了？请再测一次。",
    ),
    "help_around": (
        "Lay the instrument beside the jig, wait until it shows the same for a minute, and type that number.",
        "把仪表放在治具旁，等读数稳定一分钟，再输入这个数字。",
    ),
    "picture": ("The board in the jig, seen from above:", "板子在治具中的位置（俯视）："),
    "picture_below": ("P1, P2.. are spring contacts under the board. Parts face up.", "P1、P2……是板子下方的探针。元件面朝上。"),
    "picture_above": ("P1, P2.. are spring contacts on top of the board.", "P1、P2……是板子上方的探针。"),
    "picture_both": ("Spring contacts under the board: {below}; on top: {above}.", "板子下方的探针：{below}；上方：{above}。"),
    "wires": ("P1.. carry these signals:", "各探针对应的信号："),
    "wires_in_plugs": ("Contacts in the plugs:", "插头触点对应的信号："),
    "wire_pair": (
        "RS-485 adapter: its A (D+) to {a}, its B (D-) to {b}, its GND to {gnd}. If no board answers, swap A and B: makers do not agree on the names.",
        "RS-485 转换器：A（D+）接 {a}，B（D-）接 {b}，GND 接 {gnd}。如果每块板子都没有回答，把 A 和 B 对调：各厂家的叫法不一致。",
    ),
    "wire_can": (
        "CAN adapter: its CAN_H to {h}, its CAN_L to {l}, its GND to {gnd}. {end}",
        "CAN 适配器：CAN_H 接 {h}，CAN_L 接 {l}，GND 接 {gnd}。{end}",
    ),
    "wire_can_end": ("Switch the resistor of 120 ohm in it on: the board has none.", "打开适配器内的 120 欧终端电阻：板上没有。"),
    "wire_can_open": (
        "Switch the resistor of 120 ohm in it off: with it a board would pass that lacks its own.",
        "关闭适配器内的 120 欧终端电阻：否则漏贴终端电阻的板子也会通过。",
    ),
    "wire_can_up": ("If Linux shows it as can0, switch it on once: {command}", "如果 Linux 把它显示为 can0，先启用一次：{command}"),
    "wire_serial": ("Serial adapter: its RX to {tx}, its TX to {rx}, its GND to {gnd}.", "串口线：RX 接 {tx}，TX 接 {rx}，GND 接 {gnd}。"),
    "wire_listen": ("Serial adapter: its RX to {tx}, its GND to {gnd}. Its TX stays free.", "串口线：RX 接 {tx}，GND 接 {gnd}。TX 不接。"),
    "wire_cable": (
        "USB cable: from this computer into {plug} of the board, before the test begins. It stays there until the board leaves the jig.",
        "USB 线：开始测试前，从本电脑接到板上的 {plug}，直到板子离开治具再拔。",
    ),
    "wire_flash": ("Programming tool: its data line to {pin}, its GND to {gnd}. Do not let it feed the board.", "烧录器：数据线接 {pin}，GND 接 {gnd}。不要让它给板子供电。"),
    "keys": ("At any question: ? helps, stop ends this board.", "任何提问处：输入 ? 看帮助，输入 stop 结束这块板子。"),
    "serial_no": ("Put the next board into the jig. Its number", "把下一块板子放进治具。板子编号"),
    "serial_default": (" (Enter for {default}, q to finish): ", "（直接回车为 {default}，输入 q 结束）："),
    "serial_plain": (" (q to finish): ", "（输入 q 结束）："),
    "serial_bad": ("Letters, digits, . _ and - only, please.", "只能用字母、数字、. _ 和 -。"),
    "serial_again": ("Board {serial} was tested before: {result} on {time}. Test it once more?", "编号 {serial} 已经测过：{time} {result}。要再测一次吗？"),
    "unfinished": (
        "Board {serial} was not finished last time. Switch the supply off and leave the board in the jig: it is tested from the start.",
        "板子 {serial} 上次没有测完。请关掉电源，把板子留在治具里，从头再测。",
    ),
    "step": ("Step {n} of {all}: ", "第 {n}/{all} 步："),
    # Steps have English names in the plan.
    "name_measure_ohms": ("", "{net} 对地电阻"),
    "name_measure_plugs": ("", "插头触点之间的电阻"),
    "name_measure_drop": ("", "{net} 的二极管压降"),
    "name_measure_farads": ("", "{net} 对地电容"),
    "name_measure_volts": ("", "{net} 电压"),
    "name_measure_supply_amps": ("", "电源电流"),
    "name_power": ("", "{net} 上电"),
    "name_flash": ("", "烧录固件"),
    "name_expect": ("what the board says", "板子发来的信息"),
    "name_send": ("", "向板子发送信息"),
    "name_operator": ("do and look", "操作与观察"),
    "ohms": ("Meter to ohms. Red to {contact}{of}, black to {ground}.", "万用表打到电阻档。红表笔接 {contact}{of}，黑表笔接 {ground}。"),
    "joined": ("Join these for it: {contact}.", "先把这些触点接在一起：{contact}。"),
    "hold": ("Hold {button} down until you have read the meter.", "按住 {button} 不放，读完数再松开。"),
    "hold_ready": ("Hold {button} down and press Enter; keep it down until the reading is there: ", "按住 {button} 不放并按回车，出现读数后再松开："),
    "drop": ("Meter to diodes. Red to {ground}, black to {contact}{of}.", "万用表打到二极管档。红表笔接 {ground}，黑表笔接 {contact}{of}。"),
    "farads": ("Meter to capacitance. Red to {contact}{of}, black to {ground}.", "万用表打到电容档。红表笔接 {contact}{of}，黑表笔接 {ground}。"),
    "volts": ("Meter to DC volts. Red to {contact}{of}, black to {ground}.", "万用表打到直流电压档。红表笔接 {contact}{of}，黑表笔接 {ground}。"),
    "of": (" ({net})", "（{net}）"),
    "amps": ("Read the current on the supply.", "读电源上显示的电流。"),
    "ask_ohms": ("What does it show, in ohms? (for example 850, 147k, 1.2M; OL if open): ", "读数是多少欧姆？（例如 850、147k、1.2M；开路输入 OL）："),
    "ask_drop": ("What does it show, in volts? (for example 0.65; OL if nothing): ", "读数是多少伏？（例如 0.65；没有读数输入 OL）："),
    "ask_farads": ("What does it show, in uF? (for example 4.7 or 100n): ", "读数是多少微法？（例如 4.7 或 100n）："),
    "ask_volts": ("What does it show, in volts? (for example 3.3): ", "读数是多少伏？（例如 3.3）："),
    "ask_amps": ("What does it show, in mA? (for example 12.5): ", "读数是多少毫安？（例如 12.5）："),
    "not_number": ("`{text}` is not a number I understand.", "看不懂“{text}”。请输入数字。"),
    "comma": (
        "`{text}` may mean two numbers. Type it without the comma, or with a point.",
        "“{text}”有两种读法。请去掉逗号，或改用小数点。",
    ),
    "help_number": (
        "Type the number on the meter. k, M, m, u and n may follow it: 4.7k is 4700. OL means the meter shows no value.",
        "输入表上的数字，后面可以带 k、M、m、u、n：4.7k 就是 4700。OL 表示表上没有读数（开路）。",
    ),
    "good": ("good: {value}", "正常：{value}"),
    "bad": ("{value}; good is {range}", "{value}；正常范围 {range}"),
    "written": (
        "Left out: this is measured on an empty chip, and this board got its firmware in an earlier test.",
        "跳过：这一步只对空芯片有效，这块板子在之前的测试中已写入固件。",
    ),
    "climbs": (
        "The number climbs for a while. Keep the leads there for {seconds} s at least, then read it.",
        "读数会慢慢上升。表笔保持接触至少 {seconds} 秒后再读。",
    ),
    "measure_again": (
        "{value} is not within {range}. See that the board sits right and the leads touch, and measure once more (Enter if it still shows the same): ",
        "{value} 不在 {range} 之内。请确认板子放正、表笔接触良好，再测一次（读数没变就直接回车）：",
    ),
    "power": ("Set the supply to {volts} and its current limit to {amps}. + to {contact} ({net}), - to {ground}. Switch it on.", "电源调到 {volts}，限流 {amps}。正极接 {contact}（{net}），负极接 {ground}。打开电源。"),
    "ask_power": ("Does it stay at {volts}? (y/n): ", "电压是否稳定在 {volts}？(y/n)："),
    "power_no": ("Switch the supply off now.", "请立刻关掉电源。"),
    "power_bad": ("the supply does not hold {volts}", "电源不能保持 {volts}"),
    "help_yes_no": ("Type y for yes or n for no, then Enter.", "输入 y（是）或 n（否），再按回车。"),
    "flash": ("Writing the firmware. Do not touch the board.", "正在烧录固件，请勿触碰板子。"),
    "flash_good": ("the firmware is written", "固件已写入"),
    "flash_bad": ("the firmware cannot be written", "固件写入失败"),
    "flash_tool": ("I cannot find the programming tool: `{tool}`.", "找不到烧录工具：{tool}。"),
    "flash_failed": ("The programming tool says:", "烧录工具报告："),
    "flash_which": (
        "Which command writes the firmware? {{image}} stands for the file, for example: {example}\nCommand (Enter to keep `{now}`, hand if you write it yourself): ",
        "用哪条命令烧录固件？{{image}} 代表固件文件，例如：{example}\n命令（直接回车保留 {now}，手动烧录输入 hand）：",
    ),
    "flash_next": ("Enter to try again, c for another command, n if this board cannot be written: ", "回车重试，c 更换命令，n 表示这块板子写不进去："),
    "flash_hand": ("Write {image} into the board with your tool. Did it work? (y/n): ", "请用您的工具把 {image} 写入板子。成功了吗？(y/n)："),
    "expect": ("Listening to the board ...", "正在接收板子的信息……"),
    "expect_good": ("it says: {line}", "收到：{line}"),
    "expect_none": ("the board says nothing within {seconds:.0f} s", "{seconds:.0f} 秒内没有收到任何信息"),
    "expect_other": ("the board does not say `{text}`; the last it said was: {line}", "没有收到“{text}”；最后收到的是：{line}"),
    "expect_never": ("the board reports a problem: {line}", "板子报告错误：{line}"),
    "expect_number": ("{name} is {value}; good is {range}", "{name} 为 {value}；正常范围 {range}"),
    "expect_around": ("{name} is {value}; with {around} beside the jig good is {range}", "{name} 为 {value}；治具旁为 {around} 时，正常范围 {range}"),
    "send": ("Talking to the board.", "正在向板子发送信息。"),
    "yes_no": (" (y/n): ", "(y/n)："),
    "said_no": ("you answered no", "操作员回答“否”"),
    "sure": ("Wait a moment and look once more. Is it so now? (y/n): ", "请稍等再看一次。现在正常了吗？(y/n)："),
    "off": ("Switch the supply off and take the board out.", "关掉电源，取出板子。"),
    "out": ("Take the board out.", "取出板子。"),
    "pass": ("Board {serial} is good. It took {seconds:.0f} s.", "板子 {serial} 合格。用时 {seconds:.0f} 秒。"),
    "fail": ("Board {serial} is bad. Step {n}, {name}: {why}.", "板子 {serial} 不合格。第 {n} 步，{name}：{why}。"),
    "aside": ("Put it with the bad ones.", "请放入不良品箱。"),
    "hints": ("Boards with one of these mistakes fail here. Look there first:", "出现以下问题的板子会在这一步失败，请先检查："),
    "more_hints": ("and {n} more", "以及另外 {n} 种"),
    "stopped": ("Board {serial} was not finished.", "板子 {serial} 没有测完。"),
    "bye": ("{good} good, {bad} bad. The list is in {file}.", "合格 {good} 块，不合格 {bad} 块。记录在 {file}。"),
    "unfelt": (
        "The jig cannot feel these contacts, so a board passes although one of them is not soldered:",
        "治具碰不到下列插座触点，其中有虚焊的板子也会通过测试：",
    ),
    "unfelt_try": (
        "Plug a real cable into each of them on every finished device, and see that the device works with it.",
        "每台成品都要在这些插座上插一次真线，确认设备工作正常。",
    ),
    "unfelt_turn": ("Into {plugs} both ways round: each way has contacts of its own.", "{plugs} 要正反各插一次：两面用的触点不同。"),
    "port_none": ("I see no serial port. Plug the USB-serial adapter in and press Enter (or type its name): ", "没有找到串口。请插上 USB 转串口线后按回车（或直接输入串口名）："),
    "port_none_can": ("I see no USB-CAN adapter. Plug it in and press Enter (or type the name of its port): ", "没有找到 USB 转 CAN 适配器。请插上后按回车（或直接输入端口名）："),
    "port_which": ("Which serial port leads to the jig?", "治具接在哪个串口上？"),
    "port_number": ("Number or name: ", "输入序号或名称："),
    "port_bad": ("I cannot open {port}: {why}", "无法打开 {port}：{why}"),
    "port_gone": ("The serial cable came off ({why}). Plug it in again and press Enter. This board starts over.", "串口线断开了（{why}）。请重新插好后按回车，这块板子从头再测。"),
    "cable_none": (
        "no serial port of the board has appeared in {seconds:.0f} s (USB cable in {plug}?)",
        "{seconds:.0f} 秒内没有出现板子的串口（USB 线插在 {plug} 上了吗？）",
    ),
    "power_cycle": ("Switch the supply off first.", "请先关掉电源。"),
    "instruments_bad": ("The instrument does not answer ({why}). Do this step by hand.", "仪器没有响应（{why}）。这一步请手动完成。"),
    "not_saved": (
        "I cannot write {path}: {why}. Put the folder where you may write, for example on the desktop.",
        "无法写入 {path}：{why}。请把文件夹放到有写入权限的位置，例如桌面。",
    ),
    "plan_none": ("plan.json is not in {folder}. Unpack the whole folder `test` again.", "{folder} 中没有 plan.json。请重新解压整个 test 文件夹。"),
    "plan_bad": ("plan.json is damaged: {why}", "plan.json 已损坏：{why}"),
    "image_none": ("The firmware {image} is missing. Unpack the whole package, not only the folder `test`.", "缺少固件 {image}。请解压整个文件包，而不只是 test 文件夹。"),
    "image_bad": ("{image} is not the firmware that belongs to this plan. Unpack the package again.", "{image} 与本测试计划不符。请重新解压文件包。"),
    "ready_port": ("serial port {port}: opens", "串口 {port}：可以打开"),
    "ready_instruments": ("instruments: {names}", "仪器：{names}"),
    "ready_tool": ("programming tool {tool}: found", "烧录工具 {tool}：已找到"),
    "ready": ("The station is ready.", "工位已就绪。"),
    "not_ready": ("The station is not ready.", "工位还没有就绪。"),
    "practise": (
        "PRACTICE. No hardware is needed: lines that start with >> say what you would see. Some boards are bad.",
        "练习模式。不需要任何硬件：以 >> 开头的行就是您会看到的现象。有些板子是坏的。",
    ),
    "practise_around": (">> Beside the jig there are {around}", ">> 治具旁为 {around}"),
    "practise_meter": (">> The meter shows {value}", ">> 万用表显示 {value}"),
    "practise_supply": (">> The supply shows {value}", ">> 电源显示 {value}"),
    "practise_steady": ("{volts} and stays there", "{volts}，并保持稳定"),
    "practise_drops": ("the lamp of the current limit, and the voltage drops", "限流灯亮，电压掉下来"),
    "practise_yes": (">> Everything is as asked", ">> 一切如提示所述"),
    "practise_no": (">> It is not so", ">> 并不是这样"),
    "practise_flash": (">> The programming tool writes the firmware", ">> 烧录工具写入固件"),
    "practise_flash_bad": (">> The programming tool finds no chip", ">> 烧录工具找不到芯片"),
    "practise_good": ("This was a good board.", "这是一块好板子。"),
    "practise_bad": ("This was a bad board: {what}.", "这是一块坏板子：{what}。"),
    "practise_right": ("Your verdict is right.", "判断正确。"),
    "practise_wrong": ("Your verdict is wrong. Read the numbers and questions once more.", "判断错误。请再仔细看读数和问题。"),
    "practise_twice": (">> The same", ">> 没有变化"),
    "more": ("above {min}", "大于 {min}"),
    "less": ("below {max}", "小于 {max}"),
    "open": ("open (OL)", "开路 (OL)"),
    "fault_missing": ("{part} is missing", "{part} 漏贴"),
    "fault_reversed": ("{part} is turned around", "{part} 装反"),
    "fault_open": ("{pin} is not soldered", "{pin} 虚焊"),
    "fault_bridge": ("solder between {a} and {b}", "{a} 与 {b} 连锡"),
}


def say(key, **values):
    return TEXT[key][LANG].format(**values)


LETTERS = {
    "P": ["####.", "#...#", "####.", "#....", "#...."],
    "A": [".###.", "#...#", "#####", "#...#", "#...#"],
    "S": [".####", "#....", ".###.", "....#", "####."],
    "F": ["#####", "#....", "####.", "#....", "#...."],
    "I": ["#####", "..#..", "..#..", "..#..", "#####"],
    "L": ["#....", "#....", "#....", "#....", "#####"],
}


def banner(word, good):
    """The word in letters that can be read across the room."""
    lines = []
    for row in range(5):
        lines.append("  ".join("".join("##" if c == "#" else "  " for c in LETTERS[letter][row]) for letter in word))
    text = "\n".join("   " + line.rstrip() for line in lines)
    if sys.stdout.isatty():
        text = "\033[1;%dm%s\033[0m" % (32 if good else 31, text)
    print("\n" + text)
    if LANG == 1:
        print("\n   " + ("合 格" if good else "不 合 格"))
    print()


# ---------------------------------------------------------------- numbers

PREFIXES = {"p": 1e-12, "n": 1e-9, "u": 1e-6, "µ": 1e-6, "μ": 1e-6, "m": 1e-3, "": 1.0, "k": 1e3, "K": 1e3, "M": 1e6, "G": 1e9}
NUMBER = re.compile(r"^([+-]?[0-9]*[.,]?[0-9]+(?:[eE][+-]?[0-9]+)?)\s*([pnuµμmkKMG]?)\s*(Ω|Ω|ohms?|Ohms?|F|V|A|欧|伏|安)?$")
OPEN_WORDS = ("ol", "0l", "o.l", "0.l", "o.l.", "open", "inf", "1.", "开路")


def plain(text):
    """Letters and digits as they are on the keys: an input method may make wide ones."""
    return unicodedata.normalize("NFKC", text).replace("。", ".").strip()


def number(text, usual):
    """What somebody typed. `usual` is the unit of a number without a prefix."""
    text = plain(text)
    if text.lower() in OPEN_WORDS:
        return math.inf
    found = NUMBER.match(text)
    if not found:
        raise ValueError(text)
    digits = found.group(1)
    if re.match(r"^[+-]?[1-9][0-9]{0,2},[0-9]{3}$", digits):
        # 1200 to some, 1.2 to others.
        raise ValueError(digits)
    value = float(digits.replace(",", "."))
    prefix = found.group(2)
    if not prefix and not found.group(3):
        return value * usual
    return value * PREFIXES[prefix]


def show(value, unit):
    """`4.7 uF`, three digits."""
    if value == math.inf or unit == "Ω" and value >= OPEN:
        return say("open")
    if value == 0:
        return "0 " + unit
    steps = [(1e9, "G"), (1e6, "M"), (1e3, "k"), (1.0, ""), (1e-3, "m"), (1e-6, "u"), (1e-9, "n"), (1e-12, "p")]
    for scale, prefix in steps:
        if abs(value) >= scale * 0.9995:
            break
    digits = "%.3g" % (value / scale)
    if "e" in digits:
        digits = "%.0f" % (value / scale)
    return "%s %s%s" % (digits, prefix, unit)


def show_range(low, high, unit):
    if high is None or high >= OPEN or high > 1e300:
        return say("more", min=show(low, unit))
    if low is None or low <= 0 and unit != "V":
        return say("less", max=show(high, unit))
    return "%s .. %s" % (show(low, unit), show(high, unit))


# ---------------------------------------------------------------- the plan


class Problem(Exception):
    """Something the operator has to put right before testing can start."""


class Plan:
    def __init__(self, folder):
        self.folder = folder
        path = os.path.join(folder, "plan.json")
        if not os.path.isfile(path):
            raise Problem(say("plan_none", folder=folder))
        try:
            with open(path, encoding="utf-8") as f:
                self.data = json.load(f)
            if self.data.get("format") != FORMAT:
                raise ValueError("format %s" % self.data.get("format"))
            self.steps = self.data["steps"]
            self.nets = self.data["nets"]
            self.contacts = {p["net"]: p["name"] for p in self.data["probes"] + self.data.get("in_plugs", [])}
            self.ground = self.data["ground"]
            self.actions = [s["action"] for s in self.steps]
            # What somebody measures beside the jig, and the numbers that have to agree with it.
            self.around = self.data.get("around", [])
            self.compared = {(c["step"], c["number"]): c for c in self.data.get("compared", [])}
            self.flash_step = next((i for i, a in enumerate(self.actions) if a["do"] == "flash"), None)
        except (ValueError, KeyError, TypeError) as e:
            raise Problem(say("plan_bad", why=e))
        self.images = self.find_images()

    def find_images(self):
        """Where each firmware lies that the plan writes; it is the one the plan was made for."""
        images = {}
        for a in self.actions:
            if a["do"] != "flash":
                continue
            path = os.path.normpath(os.path.join(self.folder, "..", a["image"]))
            if not os.path.isfile(path):
                raise Problem(say("image_none", image=a["image"]))
            with open(path, "rb") as f:
                if hashlib.sha256(f.read()).hexdigest() != a["sha256"]:
                    raise Problem(say("image_bad", image=a["image"]))
            images[a["image"]] = os.path.abspath(path)
        return images

    def command(self, a):
        """What writes this firmware unless somebody has said otherwise, and the name of that setting."""
        usual = self.data.get("tool") or "wlink flash {image}"
        own = a.get("tool") or usual
        return own, "flash" if own == usual else "flash " + (split(own) or [""])[0]

    def contact(self, net):
        return self.contacts.get(net, self.nets[net])

    def names(self, net):
        return {"contact": self.contact(net), "net": self.nets[net], "ground": self.contact(self.ground)}

    def leads(self, a):
        """Where the leads of a meter go: what the operator reads about it."""
        if a["do"] == "measure_plugs":
            return {"contact": a["at"], "of": "", "ground": a.get("against") or self.contact(self.ground)}
        net = a.get("from", a.get("net"))
        if net is None:
            return {}
        own = self.contact(net)
        of = "" if own == self.nets[net] else say("of", net=self.nets[net])
        return {"contact": own, "of": of, "ground": self.contact(a.get("to", self.ground))}

    def does(self, *kinds):
        return [a for a in self.actions if a["do"] in kinds]

    def title(self, i):
        """Name of a step in the list of results, the same in every language."""
        return self.steps[i]["name"]

    def name(self, i):
        """Name of a step for the operator."""
        a = self.actions[i]
        # Some have the title of the first words of the question that follows, others
        # a pattern in it that only this program understands.
        if LANG == 0 and a["do"] != "expect" and not a.get("prompt", "").startswith(self.title(i)):
            return self.title(i)
        net = a.get("from", a.get("net"))
        return say("name_" + a["do"], net="" if net is None else self.nets[net])

    def near(self, step, k, around):
        """Where number `k` of a step has to lie with this around the board, and which of it
        that depends on. None if nobody has measured it, or it does not depend on any."""
        c = self.compared.get((step, k))
        if c is None:
            return None
        on = [i for i, slope in enumerate(c["slopes"]) if slope]
        if any(around[i] is None for i in on):
            return None
        shift = sum(c["slopes"][i] * (around[i] - self.around[i]["usual"]) for i in on)
        return {"min": c["range"]["min"] + shift, "max": c["range"]["max"] + shift}, on

    def faults(self, step):
        return [f for f in self.data.get("faults", []) if f["step"] == step]


def around_text(a, value):
    """`23.5 °C`"""
    return ("%.3g %s" % (value * a["scale"], a["symbol"])).strip()


def around_words(plan, values, on):
    return ", ".join(around_text(plan.around[i], values[i]) for i in on)


def around_what(a):
    return a["ask"]["what_zh" if LANG == 1 else "what"]


def fault_words(f):
    return say("fault_" + f["kind"], **{k: f[k] for k in ("part", "pin", "a", "b") if k in f})


def fault_reads(f):
    """What a board with this mistake shows at the step that it fails, if that is a
    number or a line of text."""
    reads = f.get("reads") or ""
    return reads if re.match(r"^(open|`[^`]*`|-?[0-9.]+ ?[pnumkMG]?(Ω|V|A|F))$", reads) else ""


# ---------------------------------------------------------------- the serial port


class CableGone(Exception):
    pass


class PySerialPort:
    def __init__(self, serial, name, baud):
        self.port = serial.Serial(name, baud, timeout=0.05)

    def read(self):
        return self.port.read(max(1, self.port.in_waiting))

    def write(self, data):
        self.port.write(data)

    def hold_low(self, low):
        self.port.break_condition = low

    def close(self):
        self.port.close()


def port_errors():
    """What a port does that has gone, is taken or cannot do what is asked. Anything else is a mistake of this program."""
    # The errors of pyserial and Windows are OSErrors; a speed that an adapter does not know is a ValueError.
    try:
        import termios
    except ImportError:
        return (OSError, ValueError)
    return (OSError, ValueError, termios.error)


PORT_ERRORS = port_errors()


class PosixPort:
    """Linux and macOS."""

    def __init__(self, name, baud):
        import termios

        speed = getattr(termios, "B%d" % baud, None)
        if speed is None:
            raise OSError("%d baud needs pyserial: python3 -m pip install pyserial" % baud)
        self.fd = os.open(name, os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
        try:
            attributes = termios.tcgetattr(self.fd)
        except termios.error as e:
            os.close(self.fd)
            raise OSError("%s is not a serial port (%s)" % (name, e))
        control = termios.CS8 | termios.CREAD | termios.CLOCAL
        attributes[0:6] = [0, 0, control, 0, speed, speed]
        attributes[6][termios.VMIN] = 0
        attributes[6][termios.VTIME] = 0
        termios.tcsetattr(self.fd, termios.TCSANOW, attributes)
        termios.tcflush(self.fd, termios.TCIOFLUSH)

    def read(self):
        import select

        ready, _, _ = select.select([self.fd], [], [], 0.05)
        if not ready:
            return b""
        data = os.read(self.fd, 4096)
        if not data:
            raise OSError("no longer there")
        return data

    def write(self, data):
        while data:
            data = data[os.write(self.fd, data):]

    def hold_low(self, low):
        import fcntl

        mac = sys.platform == "darwin"
        on, off = (0x2000747B, 0x2000747A) if mac else (0x5427, 0x5428)
        fcntl.ioctl(self.fd, on if low else off)

    def close(self):
        os.close(self.fd)


class WindowsPort:
    """The calls of kernel32 that a serial port needs."""

    def __init__(self, name, baud):
        import ctypes
        from ctypes import wintypes

        class Control(ctypes.Structure):
            _fields_ = [
                ("DCBlength", wintypes.DWORD),
                ("BaudRate", wintypes.DWORD),
                ("flags", wintypes.DWORD),
                ("wReserved", wintypes.WORD),
                ("XonLim", wintypes.WORD),
                ("XoffLim", wintypes.WORD),
                ("ByteSize", ctypes.c_ubyte),
                ("Parity", ctypes.c_ubyte),
                ("StopBits", ctypes.c_ubyte),
                ("XonChar", ctypes.c_char),
                ("XoffChar", ctypes.c_char),
                ("ErrorChar", ctypes.c_char),
                ("EofChar", ctypes.c_char),
                ("EvtChar", ctypes.c_char),
                ("wReserved1", wintypes.WORD),
            ]

        class Timeouts(ctypes.Structure):
            _fields_ = [(n, wintypes.DWORD) for n in ("interval", "read_each", "read_all", "write_each", "write_all")]

        self.ctypes = ctypes
        self.k = ctypes.WinDLL("kernel32", use_last_error=True)
        self.k.CreateFileW.restype = wintypes.HANDLE
        self.k.CreateFileW.argtypes = [
            wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE,
        ]
        for call in (self.k.ReadFile, self.k.WriteFile):
            call.argtypes = [wintypes.HANDLE, ctypes.c_void_p, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), ctypes.c_void_p]
        for call in (self.k.GetCommState, self.k.SetCommState, self.k.SetCommTimeouts):
            call.argtypes = [wintypes.HANDLE, ctypes.c_void_p]
        for call in (self.k.SetCommBreak, self.k.ClearCommBreak, self.k.CloseHandle):
            call.argtypes = [wintypes.HANDLE]
        self.count = wintypes.DWORD
        # Read and write, nobody else, a file that exists.
        self.handle = self.k.CreateFileW("\\\\.\\" + name, 0xC0000000, 0, None, 3, 0, None)
        if self.handle is None or self.handle == wintypes.HANDLE(-1).value:
            raise ctypes.WinError(ctypes.get_last_error())
        control = Control()
        control.DCBlength = ctypes.sizeof(control)
        self.check(self.k.GetCommState(self.handle, ctypes.byref(control)))
        # Eight bits, no parity, one stop bit; binary, DTR and RTS on.
        control.BaudRate, control.ByteSize, control.Parity, control.StopBits = baud, 8, 0, 0
        control.flags = 0x1 | 0x10 | 0x1000
        self.check(self.k.SetCommState(self.handle, ctypes.byref(control)))
        # A read returns what there is, after 50 ms at the latest.
        times = Timeouts(0xFFFFFFFF, 0xFFFFFFFF, 50, 0, 1000)
        self.check(self.k.SetCommTimeouts(self.handle, ctypes.byref(times)))

    def check(self, fine):
        if not fine:
            raise self.ctypes.WinError(self.ctypes.get_last_error())

    def read(self):
        space, count = self.ctypes.create_string_buffer(4096), self.count()
        self.check(self.k.ReadFile(self.handle, space, 4096, self.ctypes.byref(count), None))
        return space.raw[: count.value]

    def write(self, data):
        count = self.count()
        self.check(self.k.WriteFile(self.handle, data, len(data), self.ctypes.byref(count), None))

    def hold_low(self, low):
        self.check(self.k.SetCommBreak(self.handle) if low else self.k.ClearCommBreak(self.handle))

    def close(self):
        self.k.CloseHandle(self.handle)


def open_port(name, baud):
    try:
        import serial
    except ImportError:
        serial = None
    if serial is not None and hasattr(serial, "Serial"):
        return PySerialPort(serial, name, baud)
    return WindowsPort(name, baud) if os.name == "nt" else PosixPort(name, baud)


def list_ports():
    if os.name == "nt":
        import winreg

        names = []
        try:
            with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"HARDWARE\DEVICEMAP\SERIALCOMM") as key:
                for i in range(winreg.QueryInfoKey(key)[1]):
                    names.append(winreg.EnumValue(key, i)[1])
        except OSError:
            pass
        return sorted(names, key=by_number)
    if sys.platform == "darwin":
        return sorted(glob.glob("/dev/cu.*usb*") + glob.glob("/dev/cu.*serial*") + glob.glob("/dev/cu.wch*"))
    return sorted(glob.glob("/dev/ttyUSB*") + glob.glob("/dev/ttyACM*"), key=by_number)


# ---------------------------------------------------------------- the CAN adapter

FD_LENGTHS = [0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 16, 20, 24, 32, 48, 64]


class Frame:
    """One frame of a CAN bus. The plan writes them as candump of can-utils does: `123#DEADBEEF`, `12345678#R2`,
    with data at the second rate of CAN FD `123##1DEADBEEF`, with one rate `123##0DEADBEEF`."""

    TEXT = re.compile(r"^([0-9A-F]{3}|[0-9A-F]{8})#(?:(#)([01])|(R)([0-8]?)$)?((?:[0-9A-F]{2})*)$", re.I)

    def __init__(self, name, extended, data=b"", fd=False, fast=False, remote=None):
        self.name, self.extended, self.data = name, extended, data
        # `remote`: how many bytes it asks for.
        self.fd, self.fast, self.remote = fd, fast, remote

    @classmethod
    def of(cls, text):
        found = cls.TEXT.match(text.strip())
        if not found:
            raise ValueError("%s is no CAN frame" % text)
        name, fd, fast, remote, asks, data = found.groups()
        remote = int(asks or 0) if remote else None
        return cls(int(name, 16), len(name) == 8, bytes.fromhex(data), bool(fd), fast == "1", remote)

    def text(self):
        name = ("%08X" if self.extended else "%03X") % self.name
        if self.remote is not None:
            return "%s#R%d" % (name, self.remote)
        return "%s#%s%s" % (name, "#%d" % self.fast if self.fd else "", self.data.hex().upper())


def can_nets():
    """Adapters that Linux shows as networks."""
    found = []
    for path in sorted(glob.glob("/sys/class/net/*/type"), key=by_number):
        try:
            with open(path) as f:
                # ARPHRD_CAN
                if f.read().strip() == "280":
                    found.append(os.path.basename(os.path.dirname(path)))
        except OSError:  # Has just gone.
            pass
    return found


def can_up(name, line):
    """The command that switches such a network on."""
    fast = line["can"]["fast"]
    return "sudo ip link set %s up type can bitrate %d%s" % (name, line["baud"], " dbitrate %d fd on" % fast if fast else "")


class NetworkCan:
    """An adapter that Linux shows as a network."""

    def __init__(self, name, line):
        import socket

        with open("/sys/class/net/%s/flags" % name) as f:
            if not int(f.read(), 16) & 1:
                raise OSError("switch it on first: %s" % can_up(name, line))
        self.socket = socket.socket(socket.AF_CAN, socket.SOCK_RAW, socket.CAN_RAW)
        try:
            if line["can"]["fast"]:
                self.socket.setsockopt(socket.SOL_CAN_RAW, socket.CAN_RAW_FD_FRAMES, 1)
            self.socket.settimeout(0.05)
            self.socket.bind((name,))
        except OSError:
            self.socket.close()
            raise

    # struct can_frame has 16 bytes, struct canfd_frame 72: name, length, flags, 2 of nothing, data.
    EXTENDED, REMOTE, TROUBLE, FAST = 0x80000000, 0x40000000, 0x20000000, 0x01

    def read(self):
        import socket

        try:
            data = self.socket.recv(72)
        except socket.timeout:
            return b""
        name, length, flags = struct.unpack("=IBB", data[:6])
        if name & self.TROUBLE:
            return b""
        extended, fd = bool(name & self.EXTENDED), len(data) == 72
        frame = Frame(name & (0x1FFFFFFF if extended else 0x7FF), extended, data[8 : 8 + length], fd, fd and bool(flags & self.FAST))
        if name & self.REMOTE:
            frame.remote = length
        return (frame.text() + "\n").encode()

    def write(self, data):
        import errno

        for text in data.decode().split():
            f = Frame.of(text)
            name = f.name | (self.EXTENDED if f.extended else 0) | (0 if f.remote is None else self.REMOTE)
            length = len(f.data) if f.remote is None else f.remote
            head = struct.pack("=IBBH", name, length, self.FAST if f.fast else 0, 0)
            try:
                self.socket.send((head + f.data).ljust(72 if f.fd else 16, b"\0"))
            except OSError as e:
                # Others still wait, for no board takes them: then this one says nothing, and that is told.
                if e.errno != errno.ENOBUFS:
                    raise

    def hold_low(self, low):
        pass

    def close(self):
        self.socket.close()


class SerialCan:
    """An adapter that is a serial port with the commands of slcan, those of CAN FD as the firmware of the CANable 2.0
    has them."""

    RATES = {10000: "S0", 20000: "S1", 50000: "S2", 100000: "S3", 125000: "S4", 250000: "S5", 500000: "S6", 1000000: "S8"}
    FAST = {0: "", 2000000: "Y2", 5000000: "Y5"}
    LINE = re.compile(rb"^(?:([trdb])([0-9A-Fa-f]{3})|([TRDB])([0-9A-Fa-f]{8}))([0-9A-Fa-f])([0-9A-Fa-f]*)$")

    def __init__(self, port, line):
        self.port = port
        self.rest = b""
        rate, fast = self.RATES.get(line["baud"]), self.FAST.get(line["can"]["fast"])
        try:
            if rate is None or fast is None:
                raise OSError("no command of slcan sets %d and %d bit/s" % (line["baud"], line["can"]["fast"]))
            # Closed it takes its settings, and every one of them tells its version.
            self.tell("C", "V")
            end = time.monotonic() + 1.0
            while not re.search(rb"[0-9A-Za-z]", self.port.read()):
                if time.monotonic() > end:
                    raise OSError("this is no CAN adapter with the commands of slcan: it does not tell its version")
            # Without repeating what nobody takes: it would reach the next board.
            self.tell(*filter(None, [rate, fast, "A0", "O"]))
        except PORT_ERRORS:
            self.port.close()
            raise

    def tell(self, *commands):
        self.port.write("".join(c + "\r" for c in commands).encode())

    def read(self):
        *lines, self.rest = re.split(rb"[\r\n\x07]", self.rest + self.port.read())
        frames = [self.frame(l) for l in lines]
        return "".join(f.text() + "\n" for f in frames if f).encode()

    def frame(self, line):
        """None for whatever else it says."""
        found = self.LINE.match(line)
        if not found:
            return None
        kind = (found.group(1) or found.group(3)).decode()
        name, extended = int(found.group(2) or found.group(4), 16), kind.isupper()
        kind, length = kind.lower(), int(found.group(5), 16)
        fd = kind in "db"
        if length > 8 and not fd:
            return None
        if kind == "r":
            return Frame(name, extended, remote=length)
        # Some write the time behind it.
        digits = found.group(6)[: 2 * FD_LENGTHS[length]].decode()
        if len(digits) < 2 * FD_LENGTHS[length]:
            return None
        return Frame(name, extended, bytes.fromhex(digits), fd, kind == "b")

    def write(self, data):
        for text in data.decode().split():
            f = Frame.of(text)
            kind = "r" if f.remote is not None else ("b" if f.fast else "d") if f.fd else "t"
            name = "%08X" % f.name if f.extended else "%03X" % f.name
            length = FD_LENGTHS.index(len(f.data)) if f.remote is None else f.remote
            self.tell("%s%s%X%s" % (kind.upper() if f.extended else kind, name, length, f.data.hex().upper()))

    def hold_low(self, low):
        pass

    def close(self):
        try:
            self.tell("C")
        except PORT_ERRORS:  # The cable is out already.
            pass
        self.port.close()


def open_line(name, line):
    """What the plan talks to a board through."""
    if not line.get("can"):
        return open_port(name, line["baud"])
    if name in can_nets():
        return NetworkCan(name, line)
    # The speed means nothing on such a port.
    return SerialCan(open_port(name, 115200), line)


def list_lines(line):
    return list_ports() + (can_nets() if line.get("can") else [])


def by_number(name):
    """COM3 comes before COM10."""
    letters, digits = re.match(r"(.*?)([0-9]*)$", name).groups()
    return letters, int(digits or 0)


class Listener:
    """Collects what the board sends, from another thread."""

    def __init__(self, port, line):
        self.port = port
        # Bytes that are no text are written as numbers, as the plan has them: "01 0A FF ".
        self.hex = line.get("hex", False)
        self.pair = line.get("pair", False)
        self.text = ""
        self.lock = threading.Lock()
        self.error = None
        self.mistake = None
        self.open = True
        self.thread = threading.Thread(target=self.listen, daemon=True)
        self.thread.start()

    def listen(self):
        while self.open:
            try:
                data = self.port.read()
            except PORT_ERRORS as e:
                if self.open:
                    self.error = e
                return
            except Exception as e:  # Told by whoever asks next: nobody looks at this thread.
                # pyserial stumbles over a port that is closed while it reads.
                if self.open:
                    self.mistake = e
                return
            if data:
                with self.lock:
                    self.text += "".join("%02X " % b for b in data) if self.hex else data.decode("latin-1")

    def alive(self):
        """False if the port has gone."""
        if self.mistake is not None:
            raise self.mistake
        return self.error is None

    def heard(self):
        if not self.alive():
            raise CableGone(self.error)
        with self.lock:
            return self.text

    def forget(self):
        with self.lock:
            self.text = ""

    def write(self, text):
        try:
            self.port.write(bytes.fromhex(text) if self.hex else text.encode("latin-1", "replace"))
        except PORT_ERRORS as e:
            raise CableGone(e)

    def hold_low(self, low):
        # A bus belongs to all that are on it, and an adapter that listens feeds nobody.
        if self.pair:
            return
        # An idle line feeds the board through its input while it has no power.
        try:
            self.port.hold_low(low)
        except PORT_ERRORS:  # Not every adapter can.
            pass

    def close(self):
        self.open = False
        self.thread.join(1.0)
        try:
            self.port.close()
        except PORT_ERRORS:  # The cable is out already.
            pass


class OwnPort:
    """The serial port that a board has over USB: it comes with the firmware and goes with every reset."""

    def __init__(self, name=None):
        self.name = name
        # What is there without the board belongs to something else.
        self.others = [] if name else list_ports()
        self.line = None
        self.text = ""

    def look(self):
        """Takes the port once it is there, and again after the board has begun anew."""
        if self.line is not None:
            if self.line.alive():
                return
            self.leave()
        for name in [self.name] if self.name else [n for n in list_ports() if n not in self.others]:
            try:
                # The speed means nothing on such a port.
                port = open_port(name, 115200)
            except PORT_ERRORS:  # Not there yet, or the system still looks at it.
                continue
            self.line = Listener(port, {})
            return

    def leave(self):
        if self.line is not None:
            with self.line.lock:
                self.text += self.line.text
            self.line.close()
            self.line = None

    def appears(self):
        end = time.monotonic() + PORT_SECONDS
        self.look()
        while self.line is None and time.monotonic() < end:
            time.sleep(0.05)
            self.look()
        return self.line is not None

    def heard(self):
        self.look()
        if self.line is None:
            return self.text
        with self.line.lock:
            return self.text + self.line.text

    def forget(self):
        """Lets the port go: who writes the firmware may need it."""
        self.leave()
        self.text = ""

    def write(self, text):
        self.look()
        if self.line is None:
            raise CableGone("no port")
        self.line.write(text)

    def hold_low(self, low):
        pass

    def close(self):
        self.leave()


# ---------------------------------------------------------------- talking to the operator


class Stop(Exception):
    """The operator does not want to go on with this board."""


def ask(question, helps=None):
    while True:
        try:
            answer = input(question)
        except EOFError:
            raise KeyboardInterrupt
        answer = answer.strip()
        if plain(answer) == "?":
            print(helps or say("keys"))
        elif plain(answer).lower() == "stop":
            raise Stop
        else:
            return answer


def yes(question):
    while True:
        answer = plain(ask(question, say("help_yes_no"))).lower()
        if answer in ("y", "yes", "j", "ja", "是", "好", "对"):
            return True
        if answer in ("n", "no", "nein", "否", "不", "不是"):
            return False
        print(say("help_yes_no"))


METERS = {
    # action: unit, unit of a bare number, entry of an instrument file
    "measure_ohms": ("Ω", 1.0, "ohms"),
    "measure_plugs": ("Ω", 1.0, "ohms"),
    "measure_drop": ("V", 1.0, "drop"),
    "measure_farads": ("F", 1e-6, "farads"),
    "measure_volts": ("V", 1.0, "volts"),
    "measure_supply_amps": ("A", 1e-3, "amps"),
}


INSTRUMENTS = ("ohms", "farads", "volts", "drop", "amps", "power_on", "power_off")


def load_instruments(station):
    """The functions of the file that the settings name."""
    name = station.get("instruments")
    if not name:
        return {}
    import importlib.util

    path = os.path.join(station.folder, name)
    try:
        spec = importlib.util.spec_from_file_location("instruments", path)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
    except Exception as e:  # The file is somebody else's program.
        raise Problem("%s: %s" % (path, e))
    found = {n: getattr(module, n) for n in INSTRUMENTS if callable(getattr(module, n, None))}
    if not found:
        raise Problem("%s: %s?" % (path, ", ".join(INSTRUMENTS)))
    return found


def understood(entry, answer):
    """The answer of an instrument as a number. A supply that is off has nothing to say."""
    if entry == "power_off":
        return 0.0
    try:
        # Some answer in words, as people do: OL, 4.7k.
        value = number(answer, 1.0) if isinstance(answer, str) else float(answer)
    except (TypeError, ValueError):
        value = math.nan
    if math.isnan(value):
        raise ValueError("%s: %r" % (entry, answer))
    return value


def climbs(a):
    """Tells whoever reads the meter to wait, if that matters."""
    if a.get("after_seconds"):
        print("    " + say("climbs", seconds="%g" % a["after_seconds"]))


def tell_leads(a, entry, leads):
    """What to do with the meter."""
    if " + " in leads.get("contact", ""):
        print("    " + say("joined", contact=leads["contact"]))
    if a.get("button"):
        print("    " + say("hold", button=a["button"]))
    print("    " + say(entry, **leads))
    climbs(a)


class Bench:
    """The real thing: a person with a meter, a serial port, a programming tool."""

    practice = False

    def __init__(self, plan, station):
        self.plan = plan
        self.station = station
        self.instruments = load_instruments(station)
        self.line = None
        # Whether somebody has switched a supply on.
        self.by_hand = False
        # What there is beside the jig, None where nobody knows.
        self.around = [None] * len(plan.around)

    def look_around(self):
        """Before the first board."""
        for i, a in enumerate(self.plan.around):
            print()
            self.around[i] = self.measure_around(a, None)
            if self.around[i] is None:
                print("    " + say("around_none"))

    def measure_around(self, a, now):
        unit = {0: ", in %s", 1: "（%s）"}[LANG] % a["symbol"] if a["symbol"] else ""
        question = say("ask_around", what=around_what(a), unit=unit, within=around_text(a, a["ask"]["within"]))
        question += say("around_skip") if now is None else say("around_same", now=around_text(a, now))
        low, high = a["range"]["min"], a["range"]["max"]
        while True:
            text = ask(question, say("help_around"))
            if not text:
                return now
            try:
                value = number(re.sub(r"\s*(°\s*C|C|c|%|度)$", "", plain(text)), 1.0) / a["scale"]
            except ValueError:
                print("    " + say("comma" if "," in plain(text) else "not_number", text=text))
                continue
            if low <= value <= high:
                return value
            print("    " + say("around_outside", value=around_text(a, value), range="%s .. %s" % (around_text(a, low), around_text(a, high))))

    def changed_around(self, on):
        """The air in a hall is another one at noon. True if somebody has measured it anew."""
        before = list(self.around)
        for i in on:
            self.around[i] = self.measure_around(self.plan.around[i], self.around[i])
        return self.around != before

    def instrument(self, entry, *values):
        """What an instrument says, or None if a person has to do it."""
        call = self.instruments.get(entry)
        if call is None:
            return None
        try:
            return understood(entry, call(*values))
        except Exception as e:  # So is this, and a person measures instead.
            print("    " + say("instruments_bad", why=e))
            return None

    def new_board(self, _serial):
        self.by_hand = False
        if self.plan.data.get("serial"):
            self.connect()
            self.line.hold_low(True)
        elif self.plan.data.get("usb"):
            if self.line is not None:
                self.line.close()
            self.line = OwnPort(self.station.get("port"))

    def listens(self):
        """False if the board never shows the serial port that it has over USB."""
        return not isinstance(self.line, OwnPort) or self.line.appears()

    def connect(self):
        if self.line is not None:
            self.line.close()
            self.line = None
        line = self.plan.data["serial"]
        refused = None
        while True:
            port = self.station.get("port") or self.choose_port(refused)
            try:
                self.line = Listener(open_line(port, line), line)
                self.station.set("port", port)
                return
            except PORT_ERRORS as e:
                print(say("port_bad", port=port, why=e))
                self.station.set("port", None)
                refused = port

    def choose_port(self, refused):
        line = self.plan.data["serial"]
        while True:
            ports = list_lines(line)
            if not ports:
                name = ask(say("port_none_can" if line.get("can") else "port_none"))
                if name:
                    return name
                continue
            # What has just been refused is not tried again before somebody says so.
            if len(ports) == 1 and ports[0] != refused:
                return ports[0]
            print(say("port_which"))
            for i, name in enumerate(ports, 1):
                print("  %d  %s" % (i, name))
            answer = ask(say("port_number"))
            digits = plain(answer)
            if re.match("^[0-9]{1,3}$", digits) and 1 <= int(digits) <= len(ports):
                return ports[int(digits) - 1]
            if answer:
                return answer

    def read(self, a, _step):
        """A number and whether an instrument read it."""
        unit, usual, entry = METERS[a["do"]]
        leads = self.plan.leads(a)
        contacts = (leads["contact"], leads["ground"]) if leads else ()
        if entry == "drop":
            contacts = contacts[::-1]
        if a.get("button") and entry in self.instruments:
            ask("    " + say("hold_ready", button=a["button"]))
        value = self.instrument(entry, *contacts)
        # What fills up behind a diode takes its time.
        ready = time.monotonic() + a.get("after_seconds", 0)
        while value is not None and time.monotonic() < ready:
            time.sleep(min(0.1, max(0.0, ready - time.monotonic())))
            value = self.instrument(entry, *contacts)
        if value is not None:
            return value, True
        tell_leads(a, entry, leads)
        return self.type_number(say("ask_" + entry), usual, signed=unit == "V"), False

    def read_again(self, a, _step, value, shown, wanted):
        """The first reading was bad: contacts do not always touch."""
        unit, usual, _ = METERS[a["do"]]
        climbs(a)
        question = "    " + say("measure_again", value=shown, range=wanted)
        return self.type_number(question, usual, value, first="", signed=unit == "V")

    def type_number(self, question, usual, enter=None, first="    ", signed=False):
        while True:
            text = ask(first + question, say("help_number"))
            if not text and enter is not None:
                return enter
            try:
                value = number(text, usual)
                # A meter that is a little off shows less than nothing.
                if value >= 0 or signed:
                    return value
            except ValueError:
                pass
            if text:
                print("    " + say("comma" if "," in plain(text) else "not_number", text=text))
            print("    " + say("help_number"))

    def power(self, a, _step):
        names = dict(self.plan.names(a["net"]), volts=show(a["volts"], "V"), amps=show(a["limit_amps"], "A"))
        holds = self.instrument("power_on", names["contact"], a["volts"], a["limit_amps"])
        if holds is None:
            self.by_hand = True
            print("    " + say("power", **names))
            holds = yes("    " + say("ask_power", **names))
        if holds and self.line is not None:
            self.line.hold_low(False)
        return bool(holds)

    def power_off(self):
        """True if nobody has to be asked to do it."""
        if self.line is not None:
            self.line.hold_low(True)
        return self.instrument("power_off") is not None and not self.by_hand

    def flash(self, a, _step):
        if self.line is not None:
            self.line.heard()
            self.line.forget()
        example, setting = self.plan.command(a)
        while True:
            command = self.station.get(setting)
            if not command:
                command = self.ask_command(setting, example, example)
            if command == "hand":
                if self.line is not None:
                    self.line.forget()
                return yes("    " + say("flash_hand", image=a["image"])), ""
            words = [w.replace("{image}", self.plan.images[a["image"]]) for w in split(command)]
            try:
                done = subprocess.run(words, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, timeout=120)
            except (OSError, IndexError):
                print("    " + say("flash_tool", tool=words[0] if words else command))
                self.ask_command(setting, example, command)
                continue
            except subprocess.TimeoutExpired:
                output, code = b"120 s", 1
            else:
                output, code = done.stdout, done.returncode
            if code == 0:
                return True, ""
            tail = [l for l in decoded(output).splitlines() if l.strip()][-4:]
            print("    " + say("flash_failed"))
            for l in tail:
                print("      | " + l)
            answer = plain(ask("    " + say("flash_next"))).lower()
            if answer.startswith("n"):
                return False, tail[-1] if tail else ""
            if answer.startswith("c"):
                self.ask_command(setting, example, command)
            if self.line is not None:
                self.line.forget()

    def ask_command(self, setting, example, now):
        command = ask("    " + say("flash_which", example=example, now=now)) or now
        self.station.set(setting, command)
        return command

    def heard(self):
        return self.line.heard()

    def send(self, text, then=()):
        begun = time.monotonic()
        self.line.write(text + "\n")
        for at, more in then:
            time.sleep(max(0.0, begun + at - time.monotonic()))
            self.line.write(more + "\n")

    def look(self, _step):
        pass

    def close(self):
        if self.line is not None:
            self.line.close()


def decoded(output):
    """What a program has written, in UTF-8 or in the encoding of this computer."""
    try:
        return output.decode("utf-8")
    except UnicodeDecodeError:
        return output.decode(locale.getpreferredencoding(False), "replace")


def split(command):
    """The words of a command line; Windows keeps its backslashes."""
    try:
        words = shlex.split(command, posix=os.name != "nt")
    except ValueError:
        return command.split()
    return [w.strip('"') for w in words]


def middle(wanted):
    """A number that is right, with as many digits as that takes. A range without ends
    takes any."""
    ends = [v for v in (wanted["min"], wanted["max"]) if v is not None]
    value = sum(ends) / len(ends) if ends else 1.0
    for digits in range(1, 9):
        text = "%.*f" % (digits, value)
        if all((end - value) * (end - float(text)) >= 0 for end in ends):
            break
    return text


class PracticeBench(Bench):
    """A board that exists only in plan.json, good or with one of its faults."""

    practice = True

    def __init__(self, plan, station, which):
        self.plan = plan
        self.station = station
        self.line = None
        self.which = which
        self.fault = None
        self.text = ""
        self.around = [a["usual"] for a in plan.around]

    def look_around(self):
        if self.around:
            print("\n" + say("practise_around", around=around_words(self.plan, self.around, range(len(self.around)))))

    def new_board(self, serial):
        faults = [f for f in self.plan.data.get("faults", []) if f["step"] is not None]
        chance = random.Random("%s %s" % (serial, self.which if self.which is not None else time.time()))
        self.fault = chance.choice(faults) if faults and chance.random() < 0.5 else None
        self.text = ""

    def fails(self, step):
        return self.fault is not None and self.fault["step"] == step

    def typical(self, a):
        low, high = a["min"] or 0.0, OPEN if a["max"] is None else a["max"]
        if high >= OPEN:
            return math.inf if low >= 1e5 else low * 3
        if a["do"] in ("measure_ohms", "measure_plugs", "measure_farads"):
            return math.sqrt(max(low, 1e-12) * high)
        return (low + high) / 2

    def read(self, a, step):
        unit, usual, entry = METERS[a["do"]]
        tell_leads(a, entry, self.plan.leads(a))
        shown = show(self.typical(a), unit)
        if self.fails(step):
            # A supply in its limit gives that much and no voltage.
            limit = sum(p["limit_amps"] for p in self.plan.does("power"))
            shown = fault_reads(self.fault) or show(limit if unit == "A" else 0, unit)
            shown = say("open") if shown == "open" else shown
        print("    " + say("practise_supply" if entry == "amps" else "practise_meter", value=shown))
        return self.type_number(say("ask_" + entry), usual), False

    def read_again(self, a, step, value, shown, wanted):
        print("    " + say("practise_twice"))
        return super().read_again(a, step, value, shown, wanted)

    def power(self, a, step):
        names = dict(self.plan.names(a["net"]), volts=show(a["volts"], "V"), amps=show(a["limit_amps"], "A"))
        print("    " + say("power", **names))
        shown = say("practise_drops") if self.fails(step) else say("practise_steady", **names)
        print("    " + say("practise_supply", value=shown))
        return yes("    " + say("ask_power", **names))

    def power_off(self):
        return False

    def flash(self, a, step):
        time.sleep(0.5)
        bad = self.fails(step)
        print("    " + say("practise_flash_bad" if bad else "practise_flash"))
        return not bad, ""

    def listens(self):
        return True

    def expecting(self, a, step):
        """The board says what a good one would, or what is written about the bad one."""
        if self.fails(step):
            said = re.search("`([^`]*)`", self.fault["reads"])
            self.text += (said.group(1) if said else "") + "\r\n"
            return
        near = [self.plan.near(step, k, self.around) for k in range(len(a.get("numbers", [])))]
        middles = [middle(n[0] if n else r) for n, r in zip(near, a.get("numbers", []))]
        pieces = a["text"].split("{}") if middles else [a["text"]]
        text = pieces[0]
        for value, piece in zip(middles, pieces[1:]):
            text += value + piece
        self.text += text + "\r\n"

    def heard(self):
        return self.text

    def send(self, text, then=()):
        pass

    def look(self, step):
        print("    " + say("practise_no" if self.fails(step) else "practise_yes"))


# ---------------------------------------------------------------- one board


class Verdict(Exception):
    """The board is bad."""


def search(wanted, count, heard):
    """The numbers of the text and where it ends, once it has come completely."""
    if not count:
        at = heard.find(wanted)
        return None if at < 0 else ([], at, at + len(wanted))
    pattern = "([-+]?[0-9]+(?:[.][0-9]+)?)".join(re.escape(p) for p in wanted.split("{}"))
    for found in re.finditer(pattern, heard):
        # More of the number may be on the way.
        if wanted.endswith("{}") and heard[found.end():] in ("", "."):
            return None
        return [float(g) for g in found.groups()], found.start(), found.end()
    return None


def line_at(heard, start, end):
    first = heard.rfind("\n", 0, start) + 1
    last = heard.find("\n", end)
    return clean(heard[first: len(heard) if last < 0 else last])


def clean(line):
    """A line for people and lists. A board that gets its power sends noise, and a NUL makes
    a list unreadable for Python before 3.11."""
    return "".join(c if c.isprintable() else " " for c in line).strip()


class Test:
    """Takes one board through the plan."""

    def __init__(self, plan, bench, serial, written=False):
        self.plan = plan
        self.bench = bench
        self.serial = serial
        # Whether an earlier test has written the firmware.
        self.written = written
        self.readings = {}
        self.powered = False
        self.read_to = 0

    def run(self):
        """None for a good board, else the number of the step and the reason."""
        for i, step in enumerate(self.plan.steps):
            print("\n" + say("step", n=i + 1, all=len(self.plan.steps)) + self.plan.name(i))
            try:
                self.step(i, step["action"])
            except Verdict as v:
                return i, str(v)
        return None

    def step(self, i, a):
        kind = a["do"]
        if self.written and self.powered and kind in METERS and i < self.plan.flash_step:
            # The limits are for an empty chip. This board has kept them, or it would
            # have no firmware.
            print("    " + say("written"))
        elif kind in METERS:
            self.measure(i, a)
        elif kind == "power":
            self.powered = True
            if not self.bench.power(a, i):
                if not self.bench.power_off():
                    print("    " + say("power_no"))
                self.powered = False
                self.note(i, "no")
                raise Verdict(say("power_bad", volts=show(a["volts"], "V")))
            self.note(i, "yes")
        elif kind == "flash":
            print("    " + say("flash"))
            self.read_to = 0
            fine, why = self.bench.flash(a, i)
            self.note(i, "yes" if fine else "no")
            self.written = self.written or fine
            if not fine:
                raise Verdict(say("flash_bad") + (" (%s)" % why if why else ""))
            print("    " + say("flash_good"))
        elif kind == "expect":
            self.expect(i, a)
        elif kind == "send":
            print("    " + say("send"))
            if not self.bench.practice:
                time.sleep(a.get("after_seconds", 0))
            self.port(i)
            self.from_now()
            self.bench.send(a["text"], a.get("then", ()))
        elif kind == "operator":
            self.operate(i, a)
        else:
            raise Problem(say("plan_bad", why=kind))

    def port(self, i):
        if not self.bench.listens():
            self.note(i, "")
            raise Verdict(say("cable_none", seconds=PORT_SECONDS, plug=self.plan.data["usb"]["plug"]))

    def from_now(self):
        """What the board has said before somebody did something is no answer to that."""
        if self.plan.data.get("serial") or self.plan.data.get("usb"):
            self.read_to = len(self.bench.heard())

    def note(self, i, value):
        self.readings[i] = value

    def measure(self, i, a):
        unit = METERS[a["do"]][0]
        low, high = a["min"], a["max"]
        # A limit without an end has none in the file, or the largest number. A meter that
        # is a little off shows less than no current.
        low = -math.inf if low is None or low < -1e300 or low == 0 and unit != "V" else low
        high = math.inf if high is None or high >= OPEN else high
        wanted = show_range(low, high, unit)
        value, by_instrument = self.bench.read(a, i)
        if not low <= value <= high and by_instrument:
            # Contacts do not always touch at once.
            time.sleep(0.5)
            value, by_instrument = self.bench.read(a, i)
        if not low <= value <= high and not by_instrument:
            value = self.bench.read_again(a, i, value, show(value, unit), wanted)
        self.note(i, "open" if value == math.inf else "%.4g" % value)
        if not low <= value <= high:
            raise Verdict(say("bad", value=show(value, unit), range=wanted))
        print("    " + say("good", value=show(value, unit)))

    def expect(self, i, a):
        print("    " + say("expect"))
        if self.bench.practice:
            self.bench.expecting(a, i)
        self.port(i)
        ranges = a.get("numbers", [])
        end = time.monotonic() + a["within_seconds"] + (0 if self.bench.practice else GRACE_SECONDS)
        # When the text was there for the first time.
        came = None
        while True:
            heard = self.bench.heard()
            now = time.monotonic()
            for bad in a.get("never", []):
                at = heard.find(bad)
                # The line may not be complete yet.
                if at >= 0 and ("\n" in heard[at:] or now > end):
                    line = line_at(heard, at, at + len(bad))
                    self.note(i, line)
                    raise Verdict(say("expect_never", line=line))
            fresh = heard[self.read_to:]
            found = search(a["text"], len(ranges), fresh)
            if found:
                came = now if came is None else came
                # What follows in the same line may be that the board has a problem.
                if "\n" in fresh[found[2]:]:
                    break
                end = came + REST_SECONDS
                if now > end or self.bench.practice:
                    break
            elif now > end:
                lines = [l for l in map(clean, fresh.splitlines()) if l]
                self.note(i, lines[-1] if lines else "")
                if not lines:
                    raise Verdict(say("expect_none", seconds=a["within_seconds"]))
                raise Verdict(say("expect_other", text=a["text"].replace("{}", "..") if ranges else a["text"], line=lines[-1]))
            time.sleep(0.02)
        numbers, start, stop = found
        self.read_to += stop
        line = line_at(fresh, start, stop)
        self.note(i, line)
        names = a["text"].split("{}")
        for k, (value, wanted, name) in enumerate(zip(numbers, ranges, names)):
            low = -math.inf if wanted["min"] is None else wanted["min"]
            high = math.inf if wanted["max"] is None else wanted["max"]
            label = (re.sub(r"[=:\s]+$", "", name).split()[-1:] or [name.strip()])[0]
            if not low <= value <= high:
                raise Verdict(say("expect_number", name=label, value="%g" % value, range="%g .. %g" % (low, high)))
            self.compare(i, k, value, label)
        print("    " + say("expect_good", line=line))

    def compare(self, i, k, value, label):
        """Holds a number against what there is beside the jig, if somebody has measured that."""
        again = not self.bench.practice
        while True:
            near = self.plan.near(i, k, self.bench.around)
            if near is None or near[0]["min"] <= value <= near[0]["max"]:
                return
            wanted, on = near
            words = {"name": label, "value": "%g" % value, "range": "%.4g .. %.4g" % (wanted["min"], wanted["max"])}
            words["around"] = around_words(self.plan, self.bench.around, on)
            if again:
                again = False
                print("    " + say("around_changed", **words))
                if self.bench.changed_around(on):
                    continue
            raise Verdict(say("expect_around", **words))

    def operate(self, i, a):
        prompt = a.get("prompt_zh") if LANG == 1 and a.get("prompt_zh") else a["prompt"]
        if a.get("acts"):
            self.from_now()
        self.bench.look(i)
        fine = yes("    " + prompt + say("yes_no"))
        if not fine and not self.bench.practice:
            fine = yes("    " + say("sure"))
        self.note(i, "yes" if fine else "no")
        if not fine:
            raise Verdict(say("said_no"))


# ---------------------------------------------------------------- the station


class Station:
    """Settings, results, and the board that is being tested."""

    def __init__(self, plan, folder, practice):
        self.plan = plan
        self.folder = folder
        self.practice = practice
        self.path = os.path.join(folder, "station.json")
        self.unfinished_path = os.path.join(folder, "unfinished.json")
        self.settings = self.load(self.path)
        name = re.sub(r"[^A-Za-z0-9._-]+", "-", "%s-%s" % (plan.data["device"], plan.data["version"])).strip("-.")
        self.header = ["serial", "time", "result", "failed_at", "why"]
        self.header += ["%s around" % a["name"] for a in plan.around] + ["seconds"]
        self.header += [plan.title(i) for i in range(len(plan.steps))]
        self.results = self.results_file(name + ("-practice" if practice else ""))
        self.good = self.bad = 0

    @staticmethod
    def load(path):
        try:
            with open(path, encoding="utf-8") as f:
                data = json.load(f)
            return data if isinstance(data, dict) else {}
        except (OSError, ValueError):
            return {}

    def get(self, name):
        return self.settings.get(name)

    def set(self, name, value):
        if self.settings.get(name) == value:
            return
        self.settings[name] = value
        if not self.practice:
            self.save(self.path, self.settings)

    @staticmethod
    def save(path, data):
        """All of it or nothing, whatever happens in between."""
        for tries in range(10):
            try:
                with open(path + ".new", "w", encoding="utf-8") as f:
                    json.dump(data, f, ensure_ascii=False, indent=2)
                os.replace(path + ".new", path)
                return
            except OSError as e:
                # On Windows a virus scanner keeps a new file to itself for a moment.
                why = e
                time.sleep(0.05)
        raise Problem(say("not_saved", path=path, why=why))

    def results_file(self, name):
        """A list with the same columns; a new one if the plan has changed."""
        n = 1
        while True:
            path = os.path.join(self.folder, "results-%s%s.csv" % (name, "" if n == 1 else "-%d" % n))
            rows = self.rows(path)
            if not rows or rows[0] == self.header:
                return path
            n += 1

    @staticmethod
    def rows(path):
        """Whatever a spreadsheet has made of the file: numbers of boards and results are
        plain letters in every encoding."""
        try:
            with open(path, newline="", encoding="utf-8-sig", errors="replace") as f:
                return [r for r in csv.reader(l.replace("\0", "") for l in f) if r]
        except OSError:
            return []

    def before(self, serial):
        """The last result of a board with this number."""
        found = [r for r in self.rows(self.results)[1:] if r[0] == serial and len(r) > 2 and r[2] in ("PASS", "FAIL")]
        return found[-1] if found else None

    def written(self, serial):
        """Whether a board with this number has got its firmware in an earlier test."""
        if self.practice or self.plan.flash_step is None:
            return False
        at = self.header.index("seconds") + 1 + self.plan.flash_step
        return any(r[0] == serial and r[at:at + 1] == ["yes"] for r in self.rows(self.results)[1:])

    def next_serial(self):
        rows = self.rows(self.results)[1:]
        if not rows:
            return "1"
        found = re.match(r"^(.*?)([0-9]+)$", rows[-1][0])
        if not found:
            return None
        return found.group(1) + str(int(found.group(2)) + 1).zfill(len(found.group(2)))

    def write(self, test, result, failed, seconds):
        row = [test.serial, datetime.datetime.now().isoformat(" ", "seconds"), result]
        row += [self.plan.title(failed[0]), failed[1]] if failed else ["", ""]
        for a, value in zip(self.plan.around, test.bench.around):
            row.append("not compared" if value is None else around_text(a, value).replace("°", ""))
        row += ["%.0f" % seconds] + [test.readings.get(i, "") for i in range(len(self.plan.steps))]
        while True:
            try:
                new = not os.path.exists(self.results) or os.path.getsize(self.results) == 0
                torn = False
                if not new:
                    with open(self.results, "rb") as f:
                        f.seek(-1, os.SEEK_END)
                        torn = f.read(1) != b"\n"
                # Excel takes a file for UTF-8 only if it starts with this mark.
                with open(self.results, "a", newline="", encoding="utf-8-sig" if new else "utf-8") as f:
                    if torn:
                        f.write("\r\n")
                    out = csv.writer(f)
                    if new:
                        out.writerow(self.header)
                    out.writerow(row)
                    f.flush()
                    os.fsync(f.fileno())
                return
            except OSError as e:
                # A spreadsheet that has the file open keeps others out of it.
                try:
                    ask("%s: %s. " % (self.results, e) + {0: "Close it and press Enter. ", 1: "请关闭该文件后按回车。"}[LANG])
                except Stop:
                    # The board is done, and its result does not get lost.
                    pass

    def begin(self, serial):
        if not self.practice:
            self.save(self.unfinished_path, {"serial": serial, "time": time.time()})

    def end(self):
        try:
            os.remove(self.unfinished_path)
        except OSError:
            pass


def picture(plan):
    """The board from above, with its contacts and what sticks out of it."""
    data = plan.data
    width, height = data["board"]["width_mm"], data["board"]["height_mm"]
    # A character is about twice as high as wide.
    columns = min(66, max(24, int(width * 1.2)))
    rows = max(6, int(round(columns * height / width / 2)))
    grid = [[" "] * (columns + 1) for _ in range(rows + 1)]

    def put(x, y, text):
        row = min(rows, max(0, int(round((1 - y / height) * rows))))
        col = int(round(x / width * columns)) - len(text) // 2
        col = min(columns + 1 - len(text), max(0, col))
        # Next to something that is there already, or below it.
        for r in [row] + [row + k * s for k in range(1, rows + 1) for s in (1, -1)]:
            if 0 <= r <= rows and all(c == " " for c in grid[r][max(0, col - 1): col + len(text) + 1]):
                grid[r][col: col + len(text)] = text
                return

    for p in data["probes"]:
        put(p["at_mm"][0], p["at_mm"][1], p["name"])
    for m in data.get("marks", []):
        put(m["at_mm"][0], m["at_mm"][1], "[%s]" % m["name"])
    edge = "+" + "-" * (columns + 3) + "+"
    return "\n".join(["  " + edge] + ["  | " + "".join(r) + " |" for r in grid] + ["  " + edge])


def introduce(plan, practice):
    data = plan.data
    print("\n" + say("title", device=data["device"], version=data["version"]))
    print(say("length", steps=len(plan.steps), seconds=data["seconds"]))
    things = [say("need_no_jig" if data.get("no_jig") else "need_jig")]
    things += [say("need_supply", volts=show(a["volts"], "V"), amps=show(a["limit_amps"], "A")) for a in plan.does("power")]
    if data.get("in_plugs") is not None:
        things.append(say("need_plugs", plugs=", ".join(data["sockets"])))
    if plan.does("measure_drop"):
        things.append(say("need_diodes"))
    if plan.does("measure_ohms", "measure_plugs"):
        things.append(say("need_low_ohms"))
    elif plan.does("measure_farads", "measure_volts"):
        things.append(say("need_meter"))
    if plan.does("flash"):
        things.append(say("need_tool"))
    if data.get("serial") and data["serial"].get("can"):
        rate, fast = data["serial"]["baud"], data["serial"]["can"]["fast"]
        linux = say("need_can_linux") if sys.platform.startswith("linux") else ""
        things.append(say("need_can", rates=say("can_rates" if fast else "can_rate", rate=rate, fast=fast), linux=linux))
    elif data.get("serial") and data["serial"].get("pair"):
        things.append(say("need_pair", baud=data["serial"]["baud"]))
    elif data.get("serial"):
        volts = data.get("serial_volts")
        things.append(say("need_serial_volts" if volts else "need_serial", baud=data["serial"]["baud"], volts=show(volts or 0, "V")))
    if data.get("usb"):
        things.append(say("need_cable"))
    if any("hair dryer" in a["prompt"] for a in plan.does("operator")):
        things.append(say("need_hot"))
    for a in plan.around:
        things.append(say("need_around", what=around_what(a), within=around_text(a, a["ask"]["within"])))
    print(say("need"))
    for thing in things:
        print("  - " + thing)
    print("\n" + say("picture"))
    print(picture(plan))
    below = [p["name"] for p in data["probes"] if p["from_below"]]
    above = [p["name"] for p in data["probes"] if not p["from_below"]]
    if below and above:
        print("  " + say("picture_both", below=" ".join(below), above=" ".join(above)))
    else:
        print("  " + say("picture_below" if below else "picture_above"))
    print("  " + say("wires") + " " + ", ".join("%s %s" % (p["name"], plan.nets[p["net"]]) for p in data["probes"]))
    if data.get("in_plugs"):
        print("  " + say("wires_in_plugs") + " " + ", ".join("%s %s" % (p["name"], plan.nets[p["net"]]) for p in data["in_plugs"]))
    ground = plan.contact(plan.ground)
    if data.get("serial"):
        port = data["serial"]
        if port.get("can"):
            end = say("wire_can_end" if port["can"]["resistor"] else "wire_can_open")
            print("  " + say("wire_can", end=end, h=plan.contact(port["tx"]), l=plan.contact(port["rx"]), gnd=ground))
            if sys.platform.startswith("linux"):
                print("  " + say("wire_can_up", command=can_up("can0", port)))
        elif port.get("pair"):
            print("  " + say("wire_pair", a=plan.contact(port["tx"]), b=plan.contact(port["rx"]), gnd=ground))
        elif port["rx"] is None:
            print("  " + say("wire_listen", tx=plan.contact(port["tx"]), gnd=ground))
        else:
            print("  " + say("wire_serial", tx=plan.contact(port["tx"]), rx=plan.contact(port["rx"]), gnd=ground))
    if data.get("usb"):
        print("  " + say("wire_cable", plug=data["usb"]["plug"]))
    for a in plan.does("flash"):
        print("  " + say("wire_flash", pin=plan.contact(a["net"]), gnd=ground))
    print("\n" + say("keys"))
    if practice:
        print("\n" + say("practise"))


def remind(plan):
    """What is left to do by hand with the boards that have passed."""
    unfelt = plan.data.get("unfelt", [])
    if not unfelt:
        return
    print("\n" + say("unfelt"))
    for u in unfelt:
        print("  - %s: %s" % (u["plug"], ", ".join(u["contacts"])))
    print(say("unfelt_try"))
    turns = [u["plug"] for u in unfelt if u["turns"]]
    if turns:
        print(say("unfelt_turn", plugs=", ".join(turns)))


def ask_serial(station):
    default = station.next_serial()
    question = say("serial_no") + (say("serial_default", default=default) if default else say("serial_plain"))
    while True:
        print()
        try:
            serial = plain(ask(question))
        except Stop:
            return None
        if serial.lower() in ("q", "quit", "exit"):
            return None
        serial = serial or default or ""
        if not re.match(r"^[A-Za-z0-9._-]{1,40}$", serial):
            print(say("serial_bad"))
            continue
        before = station.before(serial)
        try:
            if before is None or yes(say("serial_again", serial=serial, result=before[2], time=before[1]) + say("yes_no")):
                return serial
        except Stop:
            pass


def test_board(plan, bench, station, serial):
    """True if the board is good, None if nobody knows."""
    written = station.written(serial)
    while True:
        station.begin(serial)
        test = Test(plan, bench, serial, written)
        start = time.monotonic()
        try:
            bench.new_board(serial)
            failed = test.run()
        except Stop:
            if test.powered and not bench.power_off():
                print("\n" + say("off"))
            print("\n" + say("stopped", serial=serial))
            station.write(test, "STOPPED", None, time.monotonic() - start)
            station.end()
            return None
        except CableGone as e:
            print()
            if test.powered and not bench.power_off():
                print(say("power_cycle"))
            try:
                ask(say("port_gone", why=e) + " ")
            except Stop:
                station.write(test, "STOPPED", None, time.monotonic() - start)
                station.end()
                return None
            written = test.written
            continue
        except BaseException:
            # Whatever ends the program, no board stays on the supply.
            if test.powered and not bench.power_off():
                print("\n" + say("off"))
            raise
        break
    seconds = time.monotonic() - start
    result = "FAIL" if failed else "PASS"
    station.write(test, result, failed, seconds)
    station.end()
    off = test.powered and not bench.power_off()
    banner(result, not failed)
    if failed:
        print(say("fail", serial=serial, n=failed[0] + 1, name=plan.name(failed[0]), why=failed[1]))
        show_hints(plan, failed[0])
    else:
        print(say("pass", serial=serial, seconds=seconds))
    print(say("off" if off else "out") + (" " + say("aside") if failed else ""))
    return not failed


def show_hints(plan, step):
    likely = plan.faults(step)
    if not likely:
        return
    print("\n" + say("hints"))
    for f in likely[:8]:
        print("  - %s%s" % (fault_words(f), " (%s)" % fault_reads(f) if fault_reads(f) else ""))
    if len(likely) > 8:
        print("  - " + say("more_hints", n=len(likely) - 8))
    print()


def check(plan, station):
    """Whether everything is there before the first board comes."""
    fine = True
    if plan.data.get("serial"):
        line = plan.data["serial"]
        ports = [station.get("port")] if station.get("port") else list_lines(line)
        for port in ports[:1]:
            try:
                open_line(port, line).close()
                print(say("ready_port", port=port))
            except PORT_ERRORS as e:
                print(say("port_bad", port=port, why=e))
                fine = False
        if not ports:
            print(say("port_which"))
            fine = False
    try:
        found = load_instruments(station)
        if found:
            print(say("ready_instruments", names=", ".join(found)))
    except Problem as e:
        print(e)
        fine = False
    if plan.does("flash"):
        import shutil

        for own, setting in dict.fromkeys(plan.command(a) for a in plan.does("flash")):
            command = station.get(setting) or own
            tool = "hand" if command == "hand" else (split(command) or [""])[0]
            if tool == "hand" or shutil.which(tool):
                print(say("ready_tool", tool=tool))
            else:
                print(say("flash_tool", tool=tool))
                fine = False
    print(say("ready" if fine else "not_ready"))
    return 0 if fine else 1


def language(asked, settings):
    if asked:
        return 1 if asked.lower().startswith("zh") else 0
    if settings.get("lang"):
        return 1 if settings["lang"].startswith("zh") else 0
    try:
        system = locale.getlocale()[0] or os.environ.get("LANG", "")
    except ValueError:
        system = ""
    return 1 if system.lower().startswith(("zh", "chinese")) else 0


def main():
    global LANG
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")
    if hasattr(sys.stdin, "reconfigure"):
        # Whatever is on the keyboard, a wrong key must not end the program.
        sys.stdin.reconfigure(errors="replace")
    if os.name == "nt":
        os.system("")  # lets the console understand colours
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--practise", "--practice", nargs="?", const="", metavar="NUMBER", help="without hardware; a number repeats the same boards")
    p.add_argument("--check", action="store_true", help="only see whether the station is ready")
    p.add_argument("--lang", choices=["en", "zh"], help="language, 语言")
    p.add_argument("--port", help="serial port")
    p.add_argument("--flash", help="command that writes the firmware, with {image} for the file")
    p.add_argument("--folder", help="where settings and results go; else next to this file")
    o = p.parse_args()
    here = os.path.dirname(os.path.abspath(__file__))
    folder = os.path.abspath(o.folder or here)
    LANG = language(o.lang, Station.load(os.path.join(folder, "station.json")))
    practice = o.practise is not None
    try:
        plan = Plan(here)
        station = Station(plan, folder, practice)
        for name, value in (("lang", o.lang), ("port", o.port), ("flash", o.flash)):
            if value:
                station.set(name, value)
        if o.check:
            return check(plan, station)
        bench = PracticeBench(plan, station, o.practise or None) if practice else Bench(plan, station)
    except Problem as e:
        print(e)
        return 1
    introduce(plan, practice)
    unfinished = {} if practice else Station.load(station.unfinished_path)
    try:
        bench.look_around()
        while True:
            serial = unfinished.get("serial")
            unfinished = {}
            if serial:
                print("\n" + say("unfinished", serial=serial))
            else:
                serial = ask_serial(station)
            if serial is None:
                break
            good = test_board(plan, bench, station, serial)
            station.good += good is True
            station.bad += good is False
            if practice and good is not None:
                right = good == (bench.fault is None)
                print("\n" + (say("practise_good") if bench.fault is None else say("practise_bad", what=fault_words(bench.fault))))
                print(say("practise_right" if right else "practise_wrong"))
    except (KeyboardInterrupt, Stop):
        print()
    except Problem as e:
        print(e)
        return 1
    finally:
        bench.close()
    if station.good or station.bad:
        print("\n" + say("bye", good=station.good, bad=station.bad, file=station.results))
    if station.good:
        remind(plan)
    return 0


if __name__ == "__main__":
    sys.exit(main())
