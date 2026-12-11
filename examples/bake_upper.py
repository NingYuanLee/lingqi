"""Bake thirty in-betweens on every adjacent arc. Requires NumPy and OpenCV."""
from pathlib import Path

import cv2
import numpy as np
from fur_palette import profile_standing_fur

ASSETS = Path(__file__).resolve().parents[1] / "assets"
SIZE = 192
grid = np.indices((SIZE, SIZE), dtype=np.float32)[::-1].transpose(1, 2, 0).copy()
solver = cv2.DISOpticalFlow_create(cv2.DISOPTICAL_FLOW_PRESET_MEDIUM)
solver.setFinestScale(0)


def load(name):
    return cv2.imread(str(ASSETS / (name + ".png")), cv2.IMREAD_UNCHANGED)


def tile(atlas, i):
    y, x = divmod(i, 4)
    return atlas[y*SIZE:(y+1)*SIZE, x*SIZE:(x+1)*SIZE]


def warp(img, field):
    return cv2.remap(img, field, None, cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)


def warp_limb(source, coords, rigid=(), scale=(1,1)):
    # Integrate a smooth inverse displacement in small steps. A single
    # large remap can fold a thin ankle or take its toes outside the tile.
    h,w = source.shape[:2]
    base = grid[:h,:w]
    delta = cv2.GaussianBlur((coords-base).astype(np.float32),(0,0),1.15)
    for axis, extent in enumerate((w,h)):
        coordinate = base[:,:,axis]
        # Prevent artwork from leaving the tile but allow transparent space
        # below a lifting paw. This map samples source from output coordinates.
        margin = np.where(delta[:,:,axis]>0,coordinate,extent-1-coordinate)
        delta[:,:,axis] *= np.clip(margin/(extent*.075),0,1)
    delta /= 16
    for _ in range(4):
        delta += warp(delta,base+delta)
    # Preserve the local scale of the inked paw in display coordinates.
    # Move the ankle with it, then feather the correction up the leg.
    if rigid:
        nearest = np.full((h,w),np.inf)
        adjusted = delta.copy()
        for centre, source_centre, radii in rigid:
            rel = base-centre
            radius = np.sqrt(np.sum((rel/radii)**2,axis=2))
            weight = ease((1.65-radius)/.65)
            rigid_delta = source_centre+rel*scale-base
            use = (radius < nearest) & (weight > 0)
            adjusted[use] = (delta+(rigid_delta-delta)*weight[:,:,None])[use]
            nearest = np.minimum(nearest,radius)
        delta = adjusted
    return cv2.remap(source,base+delta,None,cv2.INTER_LINEAR)


def normalized(atlas, masks, i, body, mirror=False):
    img = tile(atlas, i)
    ys, xs = np.where(img[:, :, 3] > 60)
    crop = np.s_[ys.min():ys.max()+1, xs.min():xs.max()+1]
    img = img[crop].astype(np.float32)
    img[:, :, :3] *= img[:, :, 3:] / 255
    mask = np.zeros(img.shape[:2], np.uint8) if body else tile(masks, i)[crop]
    # Match the placement used by the live renderer, including mirrored cels.
    aspect = img.shape[0] / img.shape[1]
    if mirror:
        img, mask = img[:, ::-1], mask[:, ::-1]
    rgba = cv2.resize(img, (SIZE, SIZE))
    mask = cv2.resize(mask, (SIZE, SIZE))
    gray = cv2.cvtColor(rgba[:, :, :3], cv2.COLOR_BGR2GRAY)
    gray += (1 - rgba[:, :, 3] / 255) * 32
    return rgba, mask, gray.astype(np.uint8), aspect


def collar_height(frame):
    # The gold bell is visible in every standing torso cel. Measure its
    # centre inside the same alpha bounds used by the Rust renderer.
    b, g, r, alpha = frame.transpose(2, 0, 1)
    rows = np.arange(frame.shape[0])[:, None]
    occupied = np.where(alpha > 60)[0]
    top, bottom = occupied.min(), occupied.max() + 1
    bell = ((r > 170) & (g > 95) & (r > 1.12*g) & (g > 1.55*b)
            & (alpha > 180) & (rows < top + 0.32*(bottom-top)))
    return (np.median(np.where(bell)[0]) + 0.5 - top) / (bottom-top)


def align_collar(frame, target):
    current = collar_height(frame)
    # Align the neck and upper chest while pinning the outer bounds and legs.
    rows = grid[:, :, 1]
    coords = grid.copy()
    coords[:, :, 1] = np.interp(rows, [0, target*SIZE, 0.72*SIZE, SIZE],
                                [0, current*SIZE, 0.72*SIZE, SIZE])
    return cv2.remap(frame, coords, None, cv2.INTER_LINEAR)


def standing_parts(atlas):
    # Put the collar of every upright drawing at the same height above the
    # soles before generating in-betweens, including both side-on endpoints.
    calibrated = atlas.copy()
    for i in (0, *range(8, 16)):
        image = tile(atlas, i)
        y, x = np.where(image[:, :, 3] > 60)
        top, bottom = y.min(), y.max()+1
        bell = top + collar_height(image.astype(np.float32))*(bottom-top)
        target = top + 0.15*(bottom-top)
        ankle = top + 0.77*(bottom-top)
        coords = grid.copy()
        coords[:, :, 1] = np.interp(grid[:, :, 1], [0, top, target, ankle, SIZE],
                                    [0, top, bell, ankle, SIZE])
        tile(calibrated, i)[:] = cv2.remap(image, coords, None, cv2.INTER_LINEAR)
    return calibrated


# Horizontal paw centres traced at the ankle, in screen order. At the two
# profile extremes the far paw partially overlaps the near paw.
PAWS = {8:(58,110), 9:(70,132), 10:(74,136), 11:(60,138), 12:(60,138),
        13:(60,138), 14:(58,119), 15:(71,122), 0:(68,128)}
STAND_WIDTH = {8:68, 9:69, 10:70, 11:74, 12:74, 13:74, 14:70, 15:69, 0:68}


def ease(value):
    v = np.clip(value, 0, 1)
    return v*v*(3-2*v)


def planted_turn(keys, flows, edge, progress, leftward):
    start, end = edge, (edge+1)%16
    if leftward:
        start, end = end, start
        keys = keys[::-1]
        flows = flows[::-1]
        progress = 1-progress
    t = progress
    # Body placements are centred at x=96 in the live renderer. Plan contacts
    # in this fixed space before projecting back into the current cel.
    wa, wb = STAND_WIDTH[start], STAND_WIDTH[end]
    width = wa*(1-t)+wb*t
    swing = 0 if leftward else 1
    travel = ease((t-.14)/.52)
    settle = ease((t-.69)/.31)
    lift = np.sin(np.pi*np.clip((t-.14)/.52, 0, 1))**2
    shoulder = ease((t-.025)/.73)
    hip = ease((t-.17)/.82)
    muscle = np.sin(np.pi*t)**2 * (-1 if leftward else 1)
    source_id = int(t >= .5)
    source = keys[source_id][0]
    src_width = (wa, wb)[source_id]
    indices = (start,end)
    def geometry(i):
        img = keys[i][0]
        feet = PAWS[indices[i]]
        result = []
        for x in feet:
            ys = np.where(img[:,x-6:x+7,3] > 100)[0]
            result.append((x, float(ys.max())))
        return np.array(result)
    a,b = geometry(0),geometry(1)
    src = (a,b)[source_id]
    # Use one continuous leg-to-foot field; the support knee can turn while
    # the sole stays at its previous contact until the other paw has landed.
    world_a = (a[:,0]/SIZE-.5)*wa
    world_b = (b[:,0]/SIZE-.5)*wb
    timing = np.array([settle, settle])
    timing[swing] = travel
    foot_x = ((world_a+(world_b-world_a)*timing)/width+.5)*SIZE
    foot_y = a[:,1]+(b[:,1]-a[:,1])*timing
    foot_y[swing] -= lift*9
    # Piecewise horizontal correspondence preserves both paw centres even
    # in profile. The leg smoothly inherits its ankle constraint below hip.
    x,y = grid[:,:,0],grid[:,:,1]
    ankle = ease((y/SIZE-.60)/.27)
    mapped_x = np.interp(x, [0,*foot_x,SIZE],[0,*src[:,0],SIZE])
    weight = ease((x-foot_x[0])/(foot_x[1]-foot_x[0]))
    dy = (src[0,1]-foot_y[0])*(1-weight)+(src[1,1]-foot_y[1])*weight
    # Register both drawings to the same moving shoulder and hip centres.
    def row_centres(img):
        alpha = img[:,:,3]
        centres = (alpha*np.arange(SIZE)).sum(axis=1)/np.maximum(alpha.sum(axis=1),1)
        return np.interp(np.arange(SIZE),[0,38,110,147,191],
                         [centres[30],centres[38],centres[110],centres[147],centres[147]])[:,None]
    ca,cb = [row_centres(key[0]) for key in keys]
    section = ease((y/SIZE-.22)/.44)
    timing = shoulder*(1-section)+hip*section
    centre = ((ca/SIZE-.5)*wa*(1-timing)+(cb/SIZE-.5)*wb*timing)/width*SIZE+SIZE*.5
    centre += muscle*(2.2*section + 1.5*(1-section))
    upper_x = (x-centre)*width/src_width + (ca,cb)[source_id]
    # Preserve the illustrated shoulder and knee moving across the flank.
    # The measured torso centre already accounts for global translation.
    flow = flows[source_id]
    centre_flow = (cb-ca) if source_id == 0 else (ca-cb)
    amount = timing if source_id == 0 else 1-timing
    upper_x -= amount*np.clip(flow[:,:,0]-centre_flow, -24, 24)
    # Pivot the supporting leg over its contact point, with a smaller roll
    # through the sole only after the opposite paw is carrying weight.
    support = 1-swing
    near_support = np.exp(-((x-foot_x[support])/32)**2)
    knee = np.sin(np.pi*t)**2 * ease((y/SIZE-.57)/.15)*(1-ease((y/SIZE-.78)/.12))
    leg_x = upper_x*(1-ankle)+mapped_x*ankle - knee*near_support*(5 if not leftward else -5)
    foot_roll = near_support*ankle*(x-foot_x[support])*.10*np.sin(np.pi*settle)
    coords = np.stack([leg_x,y+ankle*dy+foot_roll],axis=-1)
    scale = np.array([width/src_width, 1.])
    rigid = [(np.array([foot_x[i],foot_y[i]-10]), src[i]-[0,10], (20,14)) for i in range(2)]
    return warp_limb(source,coords,rigid,scale)


# Rear paw centres on the side-on standing cel and the three crouch cels,
# measured in each cel's normalized 192-unit square from the rear forwards.
CROUCH_PAWS = np.array([[73,128], [59,107], [47,92], [36,81]], dtype=float)


def squat_step(keys, progress):
    # Right-facing source throughout. Mirrors are applied after posing.
    phase = progress
    position = phase * (len(keys)-1)
    src_id = round(position)
    source = keys[src_id][0]
    paws = CROUCH_PAWS[src_id]
    width, height = 68+11*phase, 78-17*phase
    world_start = (CROUCH_PAWS[0]/SIZE-.5)*68
    world_end = (CROUCH_PAWS[-1]/SIZE-.5)*79
    swing = np.clip((phase-np.array([.14,.52])) / np.array([.34,.33]),0,1)
    travel = ease(swing)
    lift = np.sin(np.pi*swing)**2
    sole = []
    for key, centres in zip(keys, CROUCH_PAWS):
        sole.append([np.where(key[0][:, int(cx)-4:int(cx)+5,3]>128)[0].max() for cx in centres])
    sole = np.array(sole)
    dest_x = ((world_start+(world_end-world_start)*travel)/width+.5)*SIZE
    floor_start = (sole[0]/SIZE-.98)*78
    floor_end = (sole[-1]/SIZE-.98)*61
    dest_y = ((floor_start + (floor_end-floor_start)*travel - 6*lift)/height+.98)*SIZE
    x,y = grid[:,:,0],grid[:,:,1]
    # Preserve the whole hock/ankle assembly; bend gradually above the paw.
    # Use a fixed world-space touchdown, even as the torso changes width.
    ankle = ease((y/SIZE-.68)/.20)
    split = ease((x-dest_x[0])/(dest_x[1]-dest_x[0]))
    fore = ease((x-dest_x[1]-9)/31)
    rear = (1-fore)
    knee = np.sin(np.pi*np.clip((y/SIZE-.48)/.40,0,1))**2
    flex = (1-split)*lift[0]+split*lift[1]
    # Bow the shoulders first and flex the knees together. Hold the small
    # hip rise until the second foot lands before settling onto both feet.
    brace = ease(phase/.16)*(1-ease((phase-.85)/.15))
    lean = ease(phase/.16)*(1-ease((phase-.16)/.48))
    hip = (1-ease((x/SIZE-.30)/.40))*(1-ankle)
    base_x = x-rear*5*knee*(flex+.4*brace)
    base_y = y+hip*brace*5-fore*(1-ankle)*lean*6
    # Carry the two hocks on one continuous sampling surface. Hard
    # partitions between separately shifted strips opened holes in the leg.
    between = ease((x-dest_x[0])/(dest_x[1]-dest_x[0]))
    dx = paws-dest_x
    dy = sole[src_id]-dest_y
    attach = rear*ankle
    coords = np.stack([base_x+attach*(dx[0]+between*(dx[1]-dx[0])),
                       base_y+attach*(dy[0]+between*(dy[1]-dy[0]))],axis=-1)
    source_phase = src_id/(len(keys)-1)
    scale = np.array([width/(68+11*source_phase),height/(78-17*source_phase)])
    rigid = [(np.array([dest_x[i],dest_y[i]])-[0,9]/scale,
              np.array([paws[i],sole[src_id,i]-9]),(15,13)) for i in range(2)]
    return warp_limb(source,coords,rigid,scale)



# Sole landmarks in screen order (outside hind, two front, outside hind).
# The far hind paw is partly obscured at the two oblique angles.
LOW_CONTACTS = {3:(32,89,159,181), 4:(12,47,138,179), 5:(8,26,91,154)}
LOW_SIZE = {3:(82,50), 4:(76,49), 5:(82,50)}


def low_turn(keys, fields, edge, phase, backward, paw_order=None):
    ids = (edge, edge+1)
    if backward:
        phase = 1-phase
        ids = ids[::-1]
        keys = keys[::-1]
        fields = fields[::-1]
    start, end = ids
    wa, ha = LOW_SIZE[start]
    wb, hb = LOW_SIZE[end]
    width, height = wa+(wb-wa)*phase, ha+(hb-ha)*phase
    # Only one paw swings at a time; each landing precedes the next lift.
    order = paw_order or ((1,3,2,0) if backward else (2,0,1,3))
    phases = np.zeros(4)
    for step, paw in enumerate(order):
        phases[paw] = np.clip((phase-.035-step*.235)/.215,0,1)
    timing = ease(phases)
    x0,x1 = [np.asarray(LOW_CONTACTS[i]) for i in ids]
    def soles(key, centres):
        alpha = key[0][:,:,3]
        return np.array([np.where(alpha[:,v-3:v+4]>120)[0].max() for v in centres])
    y0,y1 = soles(keys[0],x0),soles(keys[1],x1)
    wx0,wx1 = (x0/SIZE-.5)*wa,(x1/SIZE-.5)*wb
    wy0,wy1 = (y0/SIZE-.98)*ha,(y1/SIZE-.98)*hb
    foot_x = (.5+(wx0+(wx1-wx0)*timing)/width)*SIZE
    foot_y = (.98+(wy0+(wy1-wy0)*timing-4.5*np.sin(np.pi*phases)**2)/height)*SIZE
    # Choose the nearest drawing for the chest. Follow each limb's own
    # movement clock below the hip, including during the texture handoff.
    idx = int(phase >= .5)
    src = keys[idx][0]
    xs,ys = (x1,y1) if idx else (x0,y0)
    x,y = grid[:,:,0],grid[:,:,1]
    flow = fields[idx]
    amount = (1-phase if idx else phase)
    uv = grid-amount*flow
    ankle = ease((y/SIZE-.50)/.34)
    # Move the connected leg artwork through a continuous inverse map.
    # The visible foreleg owns the overlap when a far paw passes behind it.
    visible = [0,1,2,3]
    if foot_x[1]-foot_x[0] < 9:
        visible.remove(0)
    if foot_x[3]-foot_x[2] < 9:
        visible.remove(3)
    centres = foot_x[visible]
    ankle_x = np.interp(x, centres, xs[visible]-centres)
    ankle_y = np.interp(x, centres, ys[visible]-foot_y[visible])
    knee = np.interp(x, centres, np.sin(np.pi*phases[visible]))
    sx = uv[:,:,0]*(1-ankle)+(x+ankle_x)*ankle
    sy = uv[:,:,1]*(1-ankle)+(y+ankle_y)*ankle
    sx += (1 if backward else -1)*3*knee*np.sin(np.pi*ankle)
    coords = np.stack((sx,sy),axis=-1).astype(np.float32)
    scale = np.array([width,height])/LOW_SIZE[ids[idx]]
    rigid = [(np.array([foot_x[i],foot_y[i]])-[0,11]/scale,
              np.array([xs[i],ys[i]-11]),(16,15)) for i in visible]
    return warp_limb(src,coords,rigid,scale)



# Shoulder and paw landmarks (screen-left, screen-right), normalized to
# the same cropped cel as the renderer. A profile can hide the far foreleg.
FORE = {
    0: ((82,32,112,101),(178,55,184,94)), 1: ((98,60,121,178),(157,85,170,171)),
    2: ((91,55,100,178),(151,86,165,163)), 3: ((84,56,89,179),(151,84,160,173)),
    4: ((50,59,47,179),(141,59,138,179)), 5: ((38,84,25,173),(105,56,91,179)),
    6: ((37,86,25,163),(98,55,81,178)), 7: ((35,85,22,171),(94,60,71,178)),
    8: ((12,53,13,92),(100,36,64,103)), 9: ((19,54,19,93),(110,38,91,102)),
    10: ((22,54,24,93),(114,38,96,99)), 11: ((25,54,24,91),(130,37,125,96)),
    12: ((54,36,54,94),(154,37,164,94)), 13: ((51,37,54,94),(156,38,165,90)),
    14: ((73,39,97,94),(173,51,180,85)), 15: ((79,37,130,93),(178,53,184,89)),
}
BODY_W = [68,79,81,76,76,76,81,79,68,69,70,74,74,74,70,69]
BODY_H = [78,61,55,49,49,49,55,61,78,78,78,78,78,78,78,78]


def foreleg_sequence(atlas, strip, edge, reverse=False):
    """Resample each foreleg on its own clock in ground coordinates."""
    end = (edge+1)%16
    def endpoint(i):
        cel = normalized(atlas,None,i,True,8<=i<12)[0]
        cel[:,:,:3] *= 255 / np.maximum(1,cel[:,:,3:])
        return cv2.resize(cel,(92,92),interpolation=cv2.INTER_AREA).clip(0,255).astype(np.uint8)
    keys = [endpoint(edge)]
    for tile_ in strip:
        keys.append(tile_[2:94,2:94].copy())
    keys.append(endpoint(end))
    stack=np.asarray(keys)
    frames=np.arange(32) / 31
    dims=np.stack([np.interp(frames,[0,1],[BODY_W[edge],BODY_W[end]]),
                   np.interp(frames,[0,1],[BODY_H[edge],BODY_H[end]])],axis=1)
    pivot=np.array([.5,.98])
    xy=(np.indices((92,92),dtype=np.float32)[::-1].transpose(1,2,0)+.5)/92
    for k,tile_ in enumerate(strip,1):
        t=k/31
        world=(xy-pivot)*dims[k]
        offset=np.zeros_like(xy)
        rigid=[]
        for leg in range(2):
            # The first paw completes its reach before the second begins.
            first = (leg == (0 if edge in (4,5,6,7) else 1))
            if reverse:
                first = not first
            walk = (1-t if reverse else t)
            q=np.clip((walk-(.04 if first else .52))/.43,0,1)
            local=ease(q)
            if reverse:
                local=1-local
            def joints(progress):
                scale=dims[0]*(1-progress)+dims[-1]*progress
                if edge in (0,7):
                    # Trace the hanging wrist through the illustrated squat
                    # keys; its drop is not linear between the two endpoints.
                    side_phase=progress if edge==0 else 1-progress
                    near=leg==(0 if edge==0 else 1)
                    path=([[82,32,112,101],[95,42,135,140],[100,47,143,169],[98,60,121,178]]
                          if near else [[178,55,184,94],[161,77,174,128],[164,78,177,154],[157,85,170,171]])
                    limb=np.array([np.interp(side_phase,frames[[0,10,21,31]],col)
                                   for col in np.array(path).T]).reshape(2,2)
                    if edge==7:
                        limb[:,0]=SIZE-limb[:,0]
                else:
                    limb=(np.array(FORE[edge][leg])*(1-progress)+
                          np.array(FORE[end][leg])*progress).reshape(2,2)
                return (limb/SIZE-pivot)*scale
            shoulder,paw=joints(t)
            target=joints(local)[1]
            target[1]-=3.2*np.sin(np.pi*q)**2
            axis=paw-shoulder
            along=np.clip(np.sum((world-shoulder)*axis,axis=2)/max(1,np.dot(axis,axis)),0,1)
            delta=world-shoulder-along[:,:,None]*axis
            dist=np.linalg.norm(delta,axis=2)
            radius=12 if abs(axis[1])>24 else 10
            weight=ease((radius+4-dist)/8)*ease(along/.75)
            # Bound the joint correction before inverse sampling. This keeps
            # the illustrated limb connected even when the far paw is hidden.
            # Keep shoulder-to-wrist reach while the leg pivots. Let the
            # painted key poses supply the shortening from bending the knee.
            aim=target-shoulder
            target=shoulder+aim*(np.linalg.norm(axis)/max(.01,np.linalg.norm(aim)))
            correction=paw-target
            correction*=min(1,5.5/max(np.linalg.norm(correction),.01))
            offset+=weight[:,:,None]*correction
            to_pixel=lambda point: (point/dims[k]+pivot)*92-.5
            rigid.append((to_pixel(paw-correction),to_pixel(paw),
                          np.array([5.3,4.8])*92/dims[k]))
        uv=((world+offset)/dims[k]+pivot)*92-.5
        result=warp_limb(stack[k],uv,rigid)
        tile_[:]=0
        tile_[2:94,2:94]=result


# A one-sector turn beside straight up or down is within the waist's
# reach. Use one drawing throughout the turn so both soles stay planted.
WAIST_EDGES = (3, 4, 11, 12)


def waist_pose(image, yaw):
    ys, xs = np.where(image[:,:,3] > 60)
    x = (grid[:,:,0] - xs.min()) / (np.ptp(xs)+1)
    y = (grid[:,:,1] - ys.min()) / (np.ptp(ys)+1)
    # Shoulders lead, the waist follows. The hips and feet share identical
    # source pixels all the way through, including the two end poses.
    weight = 1-ease((y-.20)/.48)
    dx = yaw * weight * np.sin(np.pi*np.clip(x,0,1)) * .13*(np.ptp(xs)+1)
    coords = grid.copy()
    coords[:,:,0] -= dx
    return cv2.remap(image,coords,None,cv2.INTER_LINEAR)


def upper_face(master, mask, turn):
    # Small horizontal head turn around the straight-up drawing. Keep the
    # outer contour stable while moving the features and matching eye mask.
    ys, xs = np.where(master[:,:,3] > 60)
    x = (grid[:,:,0]-xs.min())/(np.ptp(xs)+1)
    y = (grid[:,:,1]-ys.min())/(np.ptp(ys)+1)
    weight = np.sin(np.pi*np.clip(x,0,1))**2
    weight *= ease((y-.02)/.20)*(1-ease((y-.78)/.22))
    coords=grid.copy()
    coords[:,:,0]-=turn*7.0*weight
    return (cv2.remap(master,coords,None,cv2.INTER_LINEAR),
            cv2.remap(mask,coords,None,cv2.INTER_LINEAR))


def soften_upper_faces():
    faces=load("rig-faces")
    eyes=load("rig-eyes")
    master=tile(faces,12).copy()
    mask=tile(eyes,12).copy()
    for direction,turn in ((11,-1.),(13,1.)):
        image,socket=upper_face(master,mask,turn)
        tile(faces,direction)[:]=image
        tile(eyes,direction)[:]=socket
    assert cv2.imwrite(str(ASSETS/"calibrated-rig-faces.png"),faces)
    assert cv2.imwrite(str(ASSETS/"calibrated-rig-eyes.png"),eyes)


# The heading strip runs from left profile through the front to right profile.
# Its low poses keep side-crouch, down-facing quadruped, and forward quadruped
# artwork separate; each pose also has its own 30-frame transitions.
DOWN_SIDE = 96
DOWN_BETWEEN = 30
DOWN_STATES = 3
DOWN_HEADINGS = 9
DOWN_HORIZONTAL_EDGES = DOWN_STATES * (DOWN_HEADINGS - 1)
DOWN_VERTICAL_EDGE_BASE = DOWN_HORIZONTAL_EDGES
DOWN_ENDPOINT_BASE = (DOWN_HORIZONTAL_EDGES + DOWN_HEADINGS * (DOWN_STATES - 1)) * DOWN_BETWEEN
DOWN_HEAD_DIRECTIONS = tuple(range(8, -1, -1))


def direct_down_body():
    standing=load("aligned-rig-parts")
    original=load("rig-parts")
    crouch=load("rig-crouch-frames")
    poses=[]
    full_keys={}
    for direction in DOWN_HEAD_DIRECTIONS:
        mirror=8 <= direction < 12
        full_key=normalized(original,None,direction,True,mirror)
        upright=normalized(standing,None,direction,True,mirror)[0].astype(np.float32)
        if direction in (0, 8):
            upright=profile_standing_fur(upright)
        # The profile endpoint uses the established forward-facing four-paw
        # crouch; the adjacent down-facing endpoint remains its own direction.
        if direction in (0, 8):
            full_key=normalized(crouch,None,2,True,direction==8)
        full_keys[direction]=full_key
        full=full_key[0].astype(np.float32)
        row=np.arange(SIZE,dtype=np.float32)[:,None,None]/SIZE
        raised_front=1-ease((row-.52)/.14)
        half=full*(1-raised_front)+upright*raised_front
        poses.extend((full,half,upright))

    cel_count=DOWN_ENDPOINT_BASE+DOWN_HEADINGS*DOWN_STATES
    atlas=np.zeros(((cel_count+3)//4,4,DOWN_SIDE,DOWN_SIDE,4),np.uint8)
    def put(index,image):
        row,col=divmod(index,4)
        atlas[row,col]=cv2.resize(image.clip(0,255),(DOWN_SIDE,DOWN_SIDE),
                                 interpolation=cv2.INTER_AREA).round().astype(np.uint8)
    gray=lambda image:(cv2.cvtColor(image[:,:,:3],cv2.COLOR_BGR2GRAY)
                       +32*(1-image[:,:,3]/255)).clip(0,255).astype(np.uint8)
    def interpolate(start,end,edge):
        forward=solver.calc(gray(start),gray(end),None)
        backward=solver.calc(gray(end),gray(start),None)
        for k in range(1,DOWN_BETWEEN+1):
            t=k/(DOWN_BETWEEN+1)
            reverse=t>.5
            source=end if reverse else start
            flow=backward if reverse else forward
            distance=1-t if reverse else t
            flow=cv2.GaussianBlur(flow,(0,0),4)
            magnitude=np.linalg.norm(flow,axis=2,keepdims=True)
            flow*=np.minimum(1,14/np.maximum(magnitude,1))
            coords=grid.copy()
            for _ in range(4):
                coords=grid-distance*warp(flow,coords)
            put(edge*DOWN_BETWEEN+k-1,cv2.remap(source,coords,None,cv2.INTER_LINEAR))
    for state in range(DOWN_STATES):
        for segment in range(DOWN_HEADINGS-1):
            interpolate(poses[segment*DOWN_STATES+state],
                        poses[(segment+1)*DOWN_STATES+state],
                        state*(DOWN_HEADINGS-1)+segment)
    for heading in range(DOWN_HEADINGS):
        for segment in range(DOWN_STATES-1):
            interpolate(poses[heading*DOWN_STATES+segment],
                        poses[heading*DOWN_STATES+segment+1],
                        DOWN_VERTICAL_EDGE_BASE+heading*2+segment)

    def transition_fields(first,second):
        return (solver.calc(first[2],second[2],None),
                solver.calc(second[2],first[2],None))

    # Leaving the front squat is a planted, ordered four-paw turn. On a right
    # turn the right forepaw and left hind paw move first; mirror the gait left.
    for segment,edge,backward,paw_order in (
        (3,4,False,(2,0)),  # left: right forepaw, then left hind paw
        (4,3,True,(1,3)),   # right: left forepaw, then right hind paw
    ):
        directions=(4,5) if not backward else (3,4)
        keys=[full_keys[d] for d in directions]
        fields=transition_fields(*keys)
        for k in range(1,DOWN_BETWEEN+1):
            frame=low_turn(keys,fields,edge,k/(DOWN_BETWEEN+1),backward,paw_order)
            put(segment*DOWN_BETWEEN+k-1,frame)

    # From the side crouch into the forward-facing quadruped pose, extend the
    # hindquarters progressively while the flow keeps the four paws connected.
    x,y=grid[:,:,0],grid[:,:,1]
    for segment,from_dir,to_dir,rear_right in ((2,5,6,True),(5,3,2,False)):
        first,second=full_keys[from_dir],full_keys[to_dir]
        fields=transition_fields(first,second)
        for k in range(1,DOWN_BETWEEN+1):
            t=k/(DOWN_BETWEEN+1)
            reverse=t>.5
            source=second[0] if reverse else first[0]
            flow=fields[int(reverse)]
            distance=1-t if reverse else t
            rear=ease((x-.48)/.34) if rear_right else ease((.52-x)/.34)
            rump=1-ease((y-.44)/.42)
            extension=1+.30*np.sin(np.pi*t)*rear*rump
            local_flow=flow*extension[:,:,None]
            coords=grid.copy()
            for _ in range(4):
                coords=grid-distance*warp(local_flow,coords)
            put(segment*DOWN_BETWEEN+k-1,
                cv2.remap(source,coords,None,cv2.INTER_LINEAR))
    for index,image in enumerate(poses):
        put(DOWN_ENDPOINT_BASE+index,image)
    atlas=atlas.transpose(0,2,1,3,4).reshape(-1,4*DOWN_SIDE,4)
    assert cv2.imwrite(str(ASSETS/"direct-down-body.png"),atlas)



def bake(name, body):
    if body:
        direct_down_body()
    if not body:
        soften_upper_faces()
    atlas = load("rig-parts" if body else "calibrated-rig-faces")
    if body:
        atlas = standing_parts(atlas)
        # Preserve the established crouch transition endpoints and their
        # planted rear paws while calibrating the upright turn poses.
        low = tile(load("rig-crouch-frames"), 2)
        tile(atlas, 1)[:] = low
        tile(atlas, 7)[:] = low[:, ::-1]
        for center, sign in ((4,-1),(12,1)):
            for offset in (-1,1):
                direction = center+offset
                pose = waist_pose(tile(atlas,center),sign*offset)
                tile(atlas,direction)[:] = pose[:,::-1] if direction==11 else pose
        assert cv2.imwrite(str(ASSETS / "aligned-rig-parts.png"), atlas)
    masks = None if body else load("calibrated-rig-eyes")
    midpoints = load("rig-body-midpoints" if body else "rig-midpoint-faces")
    midpoint_masks = None if body else load("rig-midpoint-eyes")
    side = 96
    frames = np.zeros((120*side, 4*side, 4), np.uint8)
    reverse_bodies = np.zeros_like(frames[:60*side]) if body else None
    low_back = np.zeros_like(frames[:15*side]) if body else None
    eyes = np.zeros(frames.shape[:2], np.uint8)
    crouch = load("rig-crouch-frames") if body else None
    if body:
        squat_keys = [normalized(atlas,None,0,True)] + [normalized(crouch,None,i,True) for i in range(3)]
    for edge in range(16):
        next_id = (edge + 1) % 16
        keyframes = [
            normalized(atlas, masks, edge, body, body and 8 <= edge < 12),
            normalized(midpoints, midpoint_masks, edge, body),
            normalized(atlas, masks, next_id, body, body and 8 <= next_id < 12),
        ]
        if body and edge in (0, 7):
            indices = range(3) if edge == 0 else reversed(range(3))
            keyframes[1:-1] = [normalized(crouch, None, i, True, edge == 7) for i in indices]
        if not body and edge in (11,12):
            master=tile(atlas,12)
            mask=tile(masks,12)
            ys,xs=np.where(master[:,:,3]>60)
            box=np.s_[ys.min():ys.max()+1,xs.min():xs.max()+1]
            aspect=(ys.max()-ys.min()+1)/(xs.max()-xs.min()+1)
            w=round(92/max(1,aspect))
            h=round(w*aspect)
            for k in range(1,31):
                image,socket=upper_face(master,mask,edge+k/31-12)
                row,col=divmod(edge*30+k-1,4)
                region=np.s_[row*side+2:row*side+2+h,col*side+2:col*side+2+w]
                frames[region]=cv2.resize(image[box],(w,h),interpolation=cv2.INTER_AREA)
                eyes[region]=cv2.resize(socket[box],(w,h),interpolation=cv2.INTER_AREA)
            continue
        if body and edge in WAIST_EDGES:
            center, sign = (4,-1) if edge < 8 else (12,1)
            master = tile(atlas,center)
            ys,xs = np.where(master[:,:,3]>60)
            box = np.s_[ys.min():ys.max()+1,xs.min():xs.max()+1]
            for k in range(1,31):
                cel = cv2.resize(waist_pose(master,sign*(edge+k/31-center))[box],
                                 (92,92),interpolation=cv2.INTER_AREA)
                for sheet, index in ((frames,edge*30+k-1),
                                     (reverse_bodies if edge>=8 else low_back,
                                      (edge-(8 if edge>=8 else 3))*30+k-1)):
                    row,col=divmod(index,4)
                    sheet[row*side+2:row*side+94,col*side+2:col*side+94]=cel
            continue
        if body and (edge >= 8 or edge in (3,4)):
            # Stand-to-stand drawings have homologous shoulders. The separate
            # midpoint drawings lift and lower the upper arms on every edge.
            del keyframes[1]
        fields = []
        for first, second in zip(keyframes, keyframes[1:]):
            fields.append((solver.calc(first[2], second[2], None),
                           solver.calc(second[2], first[2], None)))
        if body and (edge >= 8 or edge in (3,4)):
            stand_flows = [cv2.GaussianBlur(f, (0, 0), 5) for f in fields[0]]
        for k in range(1, 31):
            progress = k / 31
            position = progress * (len(keyframes) - 1)
            segment = int(position)
            t = position - segment
            first, second = keyframes[segment:segment+2]
            # Warp just one drawing (and its matching eye sockets) toward
            # its neighbour. Mixing their ink creates duplicate outlines.
            reverse = t > 0.5
            source, mask, _, _ = second if reverse else first
            distance = 1-t if reverse else t
            # Broad, bounded motion keeps a disappearing profile eye from
            # folding its own texture back across the muzzle.
            flow = cv2.GaussianBlur(fields[segment][int(reverse)], (0, 0), 6)
            length = np.linalg.norm(flow, axis=2, keepdims=True)
            flow *= np.minimum(1, 18 / np.maximum(length, 1))
            coords = grid
            for _ in range(4):
                coords = grid - distance * warp(flow, coords)
            frame = cv2.remap(source, coords, None, cv2.INTER_LINEAR)
            if body and edge in (0, 7):
                if edge == 0:
                    frame = squat_step(squat_keys, progress)
                else:
                    left_keys = [normalized(atlas, None, 8, True)] + squat_keys[1:]
                    frame = squat_step(left_keys, 1-progress)[:, ::-1].copy()
            if body and edge >= 8:
                frame = planted_turn(keyframes, stand_flows, edge, progress, False)
                backward = planted_turn(keyframes, stand_flows, edge, progress, True)
            if body and edge in (3,4):
                frame = low_turn(keyframes,stand_flows,edge,progress,False)
                backward = low_turn(keyframes,stand_flows,edge,progress,True)
            ha, hb = keyframes[0][3], keyframes[-1][3]
            frame[:, :, :3] *= 255 / np.maximum(frame[:, :, 3:], 1)
            ratio = ha*(1-progress) + hb*progress
            w = round((side-4)/max(1,ratio))
            h = round(w*ratio)
            row, col = divmod(edge*30 + k-1, 4)
            y, x = row*side + 2, col*side + 2
            region = np.s_[y:y+h, x:x+w]
            frames[region] = cv2.resize(frame.clip(0,255), (w,h)).round().astype(np.uint8)
            if body and (edge >= 8 or edge in (3,4)):
                # Both directions use a fixed square viewport; the renderer
                # places this viewport, not the changing visible alpha bounds.
                def pack_fixed(cel):
                    return cv2.resize(cel.clip(0,255), (92,92), interpolation=cv2.INTER_AREA).round().astype(np.uint8)
                frames[row*side:(row+1)*side,col*side:(col+1)*side] = 0
                frames[y:y+92,x:x+92] = pack_fixed(frame)
                backward[:,:,:3] *= 255 / np.maximum(backward[:,:,3:],1)
                if edge >= 8:
                    ry = y-60*side
                    reverse_bodies[ry:ry+92,x:x+92] = pack_fixed(backward)
                elif edge in (3,4):
                    br,bc = divmod((edge-3)*30+k-1,4)
                    by,bx = br*side+2,bc*side+2
                    low_back[by:by+92,bx:bx+92] = pack_fixed(backward)
            if body and edge in (0,1,2,5,6,7):
                frames[row*side:(row+1)*side,col*side:(col+1)*side] = 0
                frames[y:y+92,x:x+92] = cv2.resize(frame.clip(0,255),(92,92),interpolation=cv2.INTER_AREA).round().astype(np.uint8)
            if not body:
                mask = cv2.remap(mask, coords, None, cv2.INTER_LINEAR)
                eyes[region] = cv2.resize(mask, (w,h)).round().astype(np.uint8)
    if body:
        def tiles(sheet, first):
            return [sheet[(j//4)*side:(j//4+1)*side,(j%4)*side:(j%4+1)*side]
                    for j in range(first,first+30)]
        for edge in range(16):
            # Both low-turn directions already have four separate leg clocks.
            if edge in WAIST_EDGES:
                continue
            foreleg_sequence(atlas,tiles(frames,edge*30),edge)
            if edge>=8:
                foreleg_sequence(atlas,tiles(reverse_bodies,(edge-8)*30),edge,True)
    assert cv2.imwrite(str(ASSETS / (name + ".png")), frames)
    if body:
        assert cv2.imwrite(str(ASSETS / "low-turn-back.png"), low_back)
        assert cv2.imwrite(str(ASSETS / "standing-turn-back.png"), reverse_bodies)
    if not body:
        assert cv2.imwrite(str(ASSETS / "adjacent-turn-eyes.png"), eyes)


if __name__ == "__main__":
    bake("adjacent-turn-body", True)
    bake("adjacent-turn-face", False)
