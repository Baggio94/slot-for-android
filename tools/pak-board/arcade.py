#!/usr/bin/env python3
"""Draw the arcade cart's board, seen through a clear shell, in the style of
the other carts' boards (gen.py): FinalBurn Neo, its only core, is soldered
on it and the game's title goes on the chip at the top (home_art.rs).

usage: python3 tools/pak-board/arcade.py board.svg, then at three times its
size into assets/home/arcade_board.png and arcade_board_battery.png (no
arcade game keeps a battery: the two are the same).
"""
import pathlib
import sys
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from special import *


def text(x,y,t,size,fill=SILK,anchor="start",w=700):
    return f'<text x="{x}" y="{y}" font-family="Inter,Helvetica,Arial" font-weight="{w}" font-size="{size}" text-anchor="{anchor}" fill="{fill}">{t}</text>'


def make():
    path=[(24,7),(288,7),(304,23),(304,150),(291,150),(286,155),(286,169),(26,169),(26,155),(21,150),(8,150),(8,23)]
    b=Board(312,180,path,(17,10,295,169),(32,19,4,1),11)
    b.parts+=[text(34,24,"SLOT-ARCADE",8.5),text(34,34,"REV 1",7)]; b.block(30,14,66,24,2)
    b.chip_v(112,17,96,20); b.chip_v(224,20,30,11); b.chip_v(230,52,34,13)
    b.chip_v(94,60,124,50)
    b.over.append(text(156,89,"FBNeo",12,"#96969b","middle",500))
    b.keep.append((84,50,228,120))
    b.cap(60,46); b.cap(74,46); b.cap(236,84); b.cap(250,84,False,True)
    b.pad(244,100); b.crystal(228,124)
    for x in (23,289):
        b.over+=[circ(x,42,6.6,"#17171a",SILK,.7)]; b.block(x-9,33,18,18,2)
    b.parts+=[circ(54,86,17,"none",SILK,.7),text(54,88.8,"BAT",7.5,SILK,"middle"),rect(33,81,5,10,METAL,1,METAL_EDGE),rect(70,81,5,10,METAL,1,METAL_EDGE)]; b.block(34,66,40,40,3)
    b.over+=[text(28,146,"A1",6),text(284,146,"A32",6,SILK,"end")]
    b.keep.append((26,139,42,150)); b.keep.append((268,139,286,150))
    return b.draw(1400)


if __name__ == "__main__":
    pathlib.Path(sys.argv[1]).write_text(make())
