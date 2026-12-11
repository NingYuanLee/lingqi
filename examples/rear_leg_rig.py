"""A fixed far hind leg and a bone-driven near leg with a fixed hip pivot.

Images are premultiplied BGRA on the animation's 192-unit world canvas.
The complete far leg is always painted first. Its changing visible area is
only the result of compositing the torso and moving near leg over it.
"""
import cv2
import numpy as np

SIZE=192
Y,X=np.indices((SIZE,SIZE),dtype=np.float32)


def over(back,front):
    return front+back*(1-front[:,:,3:]/255)


def ease(t):
    t=float(np.clip(t,0,1))
    return t*t*(3-2*t)


def standing_world(atlas):
    index=(3*8+9*2)*30+8*3+2
    row,col=divmod(index,4)
    image=atlas[row*96+2:row*96+94,col*96+2:col*96+94].astype(np.float32)
    image[:,:,:3]*=image[:,:,3:]/255
    canvas=np.zeros((SIZE,SIZE,4),np.float32)
    canvas[102:180,56:137]=cv2.resize(image,(81,78),interpolation=cv2.INTER_AREA)
    return canvas


class RearLegRig:
    hip=(88.,147.)
    knee=(80.,158.)
    ankle=(89.,168.)

    def __init__(self,standing):
        # Preserve the original complete short near leg, from hip to toes.
        # Only the root fades into the torso; the ankle and paw are solid.
        polygon=np.array([(78,139),(91,139),(100,146),(105,156),
                          (105,181),(74,181),(71,169),(72,154)],np.int32)
        mask=np.zeros((SIZE,SIZE),np.uint8)
        cv2.fillPoly(mask,[polygon],255,lineType=cv2.LINE_AA)
        root=np.clip((Y-140)/9,0,1)
        self.near=(standing*(mask[:,:,None]/255)*root[:,:,None]).astype(np.float32)
        # Separate the near paw from the neighbouring far paw's fringe.
        toe_edge=105-np.clip(Y-166,0,14)*.42
        self.near*=np.clip((toe_edge-X)/2,0,1)[:,:,None]
        # The same original drawing supplies the complete hidden far leg.
        # Perspective scale is calibrated ONCE, never animated.
        scale=.88
        matrix=np.array([[scale,0,108-scale*self.hip[0]],
                         [0,scale,150.5-scale*self.hip[1]]],np.float32)
        self.support=cv2.warpAffine(self.near,matrix,(SIZE,SIZE),flags=cv2.INTER_LINEAR)
        # A smooth underside belongs to the torso; remove the old legs before
        # morphing its paintings, so they cannot retract, duplicate, or regrow.
        floor=np.interp(X[0],[48,60,72,92,125],[144,151,159,164,161])
        vertical=np.clip((Y-floor)/3,0,1)
        horizontal=np.clip((128-X)/5,0,1)
        self.body_mask=(1-vertical*horizontal)[:,:,None].astype(np.float32)

    def joints(self,t):
        rest=np.array(self.ankle,dtype=float)
        peak=np.array((72.,160.))
        landing=np.array((79.,168.))
        if t<=.12: target=rest
        elif t<.52: target=rest+(peak-rest)*ease((t-.12)/.40)
        elif t<.66: target=peak
        else: target=peak+(landing-peak)*ease((t-.66)/.34)
        hip=np.array(self.hip,dtype=float)
        l1=np.linalg.norm(np.array(self.knee)-hip)
        l2=np.linalg.norm(np.array(self.ankle)-self.knee)
        delta=target-hip; length=np.linalg.norm(delta); axis=delta/length
        a=(l1*l1-l2*l2+length*length)/(2*length)
        h=np.sqrt(max(0,l1*l1-a*a))
        knee=hip+a*axis+h*np.array((-axis[1],axis[0]))
        return hip,knee,target

    @staticmethod
    def bone_matrix(start,end,new_start,new_end):
        a=np.array(end)-start; b=np.array(new_end)-new_start
        theta=np.arctan2(b[1],b[0])-np.arctan2(a[1],a[0])
        c,s=np.cos(theta),np.sin(theta)
        rotation=np.array([[c,-s],[s,c]])
        offset=new_start-rotation@np.array(start)
        return np.column_stack((rotation,offset)).astype(np.float32)

    def matrices(self,t):
        hip,knee,ankle=self.joints(t)
        thigh=self.bone_matrix(self.hip,self.knee,hip,knee)
        shin=self.bone_matrix(self.knee,self.ankle,knee,ankle)
        paw=np.array([[1,0,ankle[0]-self.ankle[0]],
                      [0,1,ankle[1]-self.ankle[1]]],np.float32)
        return thigh,shin,paw

    def near_at(self,t):
        inverse=[cv2.invertAffineTransform(m) for m in self.matrices(t)]
        maps=[np.dstack((m[0,0]*X+m[0,1]*Y+m[0,2],
                        m[1,0]*X+m[1,1]*Y+m[1,2])) for m in inverse]
        coords=maps[0].copy()
        # The complete paw is a rigid ankle child. Its influence must be
        # measured in that child's coordinates, not the iterated shin map;
        # otherwise the shin can leak into the toe area and enlarge it.
        paw=np.clip((maps[2][:,:,1]-164)/5,0,1)[:,:,None]
        for _ in range(8):
            shin=np.clip((coords[:,:,1]-153)/10,0,1)[:,:,None]
            coords=(maps[0]*(1-shin)+maps[1]*shin)*(1-paw)+maps[2]*paw
        return cv2.remap(self.near,coords.astype(np.float32),None,cv2.INTER_LINEAR)

    def torso(self,image):
        return image*self.body_mask

    def compose(self,torso,t):
        # Identical progress drives the leg transform and the occlusion.
        return self.compose_clean(self.torso(torso),t)

    def compose_clean(self,torso,t):
        return over(over(self.support,torso),self.near_at(t))
