"""Bind the redrawn quadruped hind limbs without changing toe contacts."""
from pathlib import Path
import cv2
import numpy as np
from rear_leg_rig import RearLegRig,ease,X,Y,SIZE

ASSETS=Path(__file__).resolve().parents[1]/'assets'


def grounded_art():
    image=cv2.imread(str(ASSETS/'ground-limbs-refined-right.png'),cv2.IMREAD_UNCHANGED)
    yy,xx=np.where(image[:,:,3]>60)
    image=image[yy.min():yy.max()+1,xx.min():xx.max()+1].astype(np.float32)
    image[:,:,:3]*=image[:,:,3:]/255
    result=np.zeros((SIZE,SIZE,4),np.float32)
    result[115:183,68:164]=cv2.resize(image,(96,68),interpolation=cv2.INTER_AREA)
    return result


class RefinedDrawingRig(RearLegRig):
    hip=(88.,147.)
    knee=(92.,158.)
    ankle=(81.,168.)

    def __init__(self,standing):
        super().__init__(standing)
        art=grounded_art()
        # Calibrate the inked hind toes to the established y=179 ground line.
        leg_art=np.zeros_like(art)
        leg_art[:-2]=art[2:]
        # The new knee points forward, the hock folds back. Keep the complete
        # small paw, with a feather only where the thigh joins the rump.
        mask=np.zeros((SIZE,SIZE),np.uint8)
        cv2.fillPoly(mask,[np.array([(70,150),(87,146),(99,154),(100,164),
                                    (92,171),(96,184),(70,184),(67,168)],np.int32)],255,cv2.LINE_AA)
        root=np.clip((Y-150)/10,0,1)
        self.near=(leg_art*(mask[:,:,None]/255)*root[:,:,None]).astype(np.float32)
        # Rear foot is already at the approved near toe contact (90,179).
        # Complete far ankle/foot is a small independent limb under the belly;
        # its fixed bottom layer is never derived from a broad standing thigh.
        scale=.72
        matrix=np.array([[scale,0,118-scale*90],
                         [0,scale,179-scale*179]],np.float32)
        self.support=cv2.warpAffine(self.near,matrix,(SIZE,SIZE),flags=cv2.INTER_LINEAR)
        self.art=art

    def joints(self,t):
        rest=np.array((89.,168.))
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
        knee=hip+a*axis-h*np.array((-axis[1],axis[0]))
        return hip,knee,target

    def near_at(self,t):
        inverse=[cv2.invertAffineTransform(m) for m in self.matrices(t)]
        maps=[np.dstack((m[0,0]*X+m[0,1]*Y+m[0,2],
                        m[1,0]*X+m[1,1]*Y+m[1,2])) for m in inverse]
        coords=maps[0].copy()
        paw=np.clip((maps[2][:,:,1]-167)/4,0,1)[:,:,None]
        for _ in range(8):
            shin=np.clip((coords[:,:,1]-156)/8,0,1)[:,:,None]
            coords=(maps[0]*(1-shin)+maps[1]*shin)*(1-paw)+maps[2]*paw
        return cv2.remap(self.near,coords.astype(np.float32),None,cv2.INTER_LINEAR)


class RefinedGroundedLimbs(RearLegRig):
    """Preserve the upright painting and rigid paws; refine the bent leg.

    Both painted legs follow the same hip and ankle path before interpolating
    a single opaque silhouette. The complete original paw is then restored
    as a rigid ankle child, so a slimmer bent calf cannot shrink its toes.
    """
    def __init__(self,standing):
        super().__init__(standing)
        self.drawing=RefinedDrawingRig(standing)
        self.art=self.drawing.art
        # Retain the complete planted paw. Only the upper far shin is drawn
        # from the new slim artwork; this layer is fixed for the whole action.
        paw=np.clip((Y-166)/5,0,1)[:,:,None]
        self.support=self.drawing.support*(1-paw)+self.support*paw

    @staticmethod
    def signed(alpha):
        mask=(alpha>100).astype(np.uint8)
        return cv2.distanceTransform(mask,cv2.DIST_L2,3)-cv2.distanceTransform(1-mask,cv2.DIST_L2,3)

    def near_at(self,t):
        original=super().near_at(t)
        phase=ease((t-.12)/.70)
        if phase==0.: return original
        refined=self.drawing.near_at(t)
        if phase==1.: result=refined.copy()
        else:
            # One contour, never two translucent limbs overlaid.
            distance=(1-phase)*self.signed(original[:,:,3])+phase*self.signed(refined[:,:,3])
            alpha=np.clip((distance+.6)/1.2,0,1)*255
            endpoint=ease(min(phase,1-phase)/.18)
            painted=original[:,:,3] if phase<.5 else refined[:,:,3]
            alpha=painted*(1-endpoint)+alpha*endpoint
            a=original[:,:,3:]/255; b=refined[:,:,3:]/255
            color=(original[:,:,:3]*(1-phase)+refined[:,:,:3]*phase)/np.maximum(a*(1-phase)+b*phase,.001)
            result=np.dstack((color*(alpha[:,:,None]/255),alpha)).astype(np.float32)
        # Paw registration comes from the original rigid ankle transform.
        delta=self.joints(t)[2][1]-self.ankle[1]
        paw=np.clip((Y-delta-164)/5,0,1)[:,:,None]
        return result*(1-paw)+original*paw
