"""Bake reversible direct transitions between the frontal face and directions 9–15."""
import cv2
import numpy as np
from bake_upper import load, normalized, solver, grid, warp, ASSETS

SIDE=96
BETWEEN=30
faces=load('calibrated-rig-faces')
masks=load('calibrated-rig-eyes')
directions=list(range(9,16))+[0,8,3,4,5,2,6]
rows=(len(directions)*BETWEEN+3)//4
colors=np.zeros((rows*SIDE,4*SIDE,4),np.uint8)
eyes=np.zeros((rows*SIDE,4*SIDE),np.uint8)
for direction_index,direction in enumerate(directions):
    start=normalized(faces,masks,16,False)
    end=normalized(faces,masks,direction,False)
    forward=solver.calc(start[2],end[2],None)
    backward=solver.calc(end[2],start[2],None)
    for k in range(1,BETWEEN+1):
        t=k/(BETWEEN+1)
        reverse=t>.5
        source=end if reverse else start
        flow=cv2.GaussianBlur(backward if reverse else forward,(0,0),5)
        mag=np.linalg.norm(flow,axis=2,keepdims=True)
        flow*=np.minimum(1,16/np.maximum(mag,1))
        distance=1-t if reverse else t
        coords=grid.copy()
        for _ in range(4): coords=grid-distance*warp(flow,coords)
        frame=cv2.remap(source[0],coords,None,cv2.INTER_LINEAR)
        mask=cv2.remap(source[1],coords,None,cv2.INTER_LINEAR)
        frame[:,:,:3]*=255/np.maximum(frame[:,:,3:],1)
        index=direction_index*BETWEEN+k-1
        row,col=divmod(index,4)
        # normalized() stretches both source faces to a square for optical
        # flow. Restore their actual proportions before packing: the runtime
        # derives head height from the alpha bounds of each individual cel.
        # Leaving every in-between square makes the head jump vertically at
        # both ends of the transition.
        aspect=start[3]*(1-t)+end[3]*t
        width=round((SIDE-4)/max(1.,aspect))
        height=round(width*aspect)
        x=col*SIDE+(SIDE-width)//2
        y=row*SIDE+(SIDE-height)//2
        colors[y:y+height,x:x+width]=cv2.resize(frame.clip(0,255),(width,height),interpolation=cv2.INTER_AREA).round().astype(np.uint8)
        eyes[y:y+height,x:x+width]=cv2.resize(mask,(width,height),interpolation=cv2.INTER_AREA)
assert cv2.imwrite(str(ASSETS/'center-head-transitions.png'),colors)
assert cv2.imwrite(str(ASSETS/'center-head-eyes.png'),eyes)
