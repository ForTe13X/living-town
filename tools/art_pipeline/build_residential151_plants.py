"""Build original small evergreen, flowering shrub and sedge clumps in metres."""

from argparse import ArgumentParser
from math import cos, pi, sin, sqrt, tau
from pathlib import Path
from random import Random
from tempfile import TemporaryDirectory

from PIL import Image

from build_civic82_flowering_clump import GUTTER, TILE, blade, frame, leaf, pipe, ring
from build_court_props import Model, ROOT, unit


UP = ((1, 0, 0), (0, 1, 0), (0, 0, 1))
GOLDEN = 2.399963
SWATCHES = (
    ((47, 74, 37), (98, 128, 63)),
    ((42, 82, 48), (80, 122, 65)),
    ((52, 93, 44), (109, 143, 77)),
    ((61, 92, 53), (137, 157, 83)),
    ((84, 70, 45), (136, 118, 72)),
    ((133, 91, 115), (222, 174, 187)),
    ((157, 108, 132), (243, 207, 207)),
    ((168, 152, 111), (230, 215, 169)),
)


def atlas(folder):
    rng = Random(151449)
    picture = Image.new('RGB', (4*TILE, 2*TILE))
    pixels = picture.load()
    span = TILE - 2*GUTTER - 1
    for tile, (base, tip) in enumerate(SWATCHES):
        for y in range(TILE):
            along = 1 - max(0., min(1., (y - GUTTER)/span))
            for x in range(TILE):
                across = abs(2*max(0., min(1., (x-GUTTER)/span))-1.)
                grain = rng.uniform(-3.3, 3.3)
                if tile < 4:
                    grain += 18 * max(0., 1.-10*across)
                    slit = abs((8.8*along-2.5*across) % 1. - .5)
                    grain += (3.-across)*max(0., 1.-5*slit) - 13*across**2
                elif tile == 4:
                    grain += 7 * cos(21 * across + 4 * along) - 6 * across
                else:
                    grain += 5 * cos(13 * across) - 10 * across**2
                blend = 0.24 + 0.69*along
                pixels[(tile%4)*TILE+x, (tile//4)*TILE+y] = tuple(
                    round(max(0, min(255, a+(b-a)*blend+grain))) for a, b in zip(base,tip,strict=True)
                )
    picture.save(folder / 'front-garden-leaves.jpg', quality=94, subsampling=0)


def stalk(m, mat, start, end, radius, tile=4):
    axis = tuple(b-a for a,b in zip(start,end,strict=True))
    length = sqrt(sum(x*x for x in axis))
    axes = frame(unit(axis))
    pipe(m,mat,tile,(ring(start,axes,0,radius,6),ring(start,axes,length,radius*.43,6)))


def evergreen(m, mat):
    rng = Random(151117)
    for i in range(10):
        angle = i * GOLDEN
        height = rng.uniform(.25,.48)
        reach = rng.uniform(.065,.166)
        tip = (reach*cos(angle),height,reach*sin(angle))
        foot = (0.,0.,0.)
        stalk(m,mat,foot,tip,rng.uniform(.005,.010))
        for j in range(10):
            phase = j*GOLDEN+angle
            step = .40+.60*j/9
            origin = (tip[0]*step,height*step,tip[2]*step)
            leaf(m,mat,rng,origin,phase,rng.uniform(.083,.148),rng.uniform(.017,.029),
                 rng.uniform(.039,.097),j%2)


def flowering(m, mat):
    rng = Random(151206)
    for i in range(7):
        angle = GOLDEN*i
        height = rng.uniform(.309,.515)
        reach = rng.uniform(.052,.157)
        center=(reach*cos(angle),height,reach*sin(angle))
        stalk(m,mat,(0.,0.,0.),center,rng.uniform(.004,.008))
        for j in range(4):
            start = tuple(value*(.27+.145*j) for value in center)
            leaf(m,mat,rng,start,angle+j*GOLDEN,rng.uniform(.12,.184),rng.uniform(.025,.040),
                 rng.uniform(.045,.094),2)
        # Tight open heads with individually folded florets across a shallow dome.
        size = rng.uniform(.073,.100)
        for j in range(13):
            theta = angle+j*GOLDEN
            radius = size*sqrt(j/12)
            x = center[0]+radius*cos(theta)
            z = center[2]+radius*sin(theta)
            y = height + sqrt(max(0., size*size-radius*radius))*.63
            start = (x,y,z)
            for k in range(4):
                petal = tau*k/4 + theta
                length = rng.uniform(.016,.025)
                keys = ((0.,0.,.001,0.,0.), (length*.56,.004,length*.32,.002,0.),
                        (length,.001,length*.09,0.,0.))
                blade(m,mat,5+(j+k+i)%2,start,UP,petal,keys)


def sedge(m, mat):
    rng = Random(151360)
    for i in range(43):
        a = i*GOLDEN
        reach = rng.uniform(.112,.301)
        rise = rng.uniform(.21,.456) - reach*.34
        width = rng.uniform(.006,.013)
        keys = ((0.,0.,width*.24,0.,0.), (reach*.26,rise*.62,width,.004,0.),
                (reach*.57,rise,width*.82,.004,.002), (reach*.83,rise*.94,width*.44,.001,.002),
                (reach,rise*.67,.001,0.,0.))
        blade(m,mat,3,(0.,0.,0.),UP,a,keys)
    for i in range(7):
        a = (i+2)*GOLDEN
        reach = rng.uniform(.11,.223)
        tip=(reach*cos(a),rng.uniform(.35,.472),reach*sin(a))
        stalk(m,mat,(0.,0.,0.),tip,.004,3)
        for j in range(4):
            x,y,z = tip
            length = .025 - .003*j
            blade(m,mat,7,(x,y-.009*j,z),UP,a+j*pi*.65,
                  ((0.,0.,.002,0.,0.), (length*.59,.009,length*.22,.001,0.),
                   (length,.002,.0008,0.,0.)))


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--output',type=Path,default=ROOT/'assets/kits/models')
    output=parser.parse_args().output
    output.mkdir(parents=True,exist_ok=True)
    with TemporaryDirectory() as scratch:
        source=Path(scratch)
        atlas(source)
        for original in (evergreen,flowering,sedge):
            m=Model(f'frontgarden151-{original.__name__}',source)
            matte=m.material('Vegetation and small branches',(1.,1.,1.),.71,base='front-garden-leaves.jpg')
            m.materials[matte]['doubleSided']=True
            original(m,matte)
            m.write(output)


if __name__ == '__main__':
    main()
