"""Physical/occlusion regressions for the separate rear-leg animation layers."""
import unittest
from pathlib import Path
import cv2
import numpy as np
from rear_leg_rig import RearLegRig,standing_world
from refined_grounded_limbs import RefinedGroundedLimbs


class RearLegChecks(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        atlas=cv2.imread(str(Path(__file__).resolve().parents[1]/'assets/direct-down-body.png'),-1)
        cls.standing=standing_world(atlas)
        cls.rig=RearLegRig(cls.standing)

    def test_fixed_hip_and_rigid_bone_lengths(self):
        r=self.rig
        rest1=np.linalg.norm(np.array(r.knee)-r.hip)
        rest2=np.linalg.norm(np.array(r.ankle)-r.knee)
        for t in np.linspace(0,1,61):
            hip,knee,ankle=r.joints(t)
            np.testing.assert_array_equal(hip,r.hip)
            self.assertAlmostEqual(np.linalg.norm(knee-hip),rest1,places=5)
            self.assertAlmostEqual(np.linalg.norm(ankle-knee),rest2,places=5)
            thigh,shin,paw=r.matrices(t)
            np.testing.assert_allclose(thigh@[*r.hip,1],r.hip,atol=1e-4)
            np.testing.assert_allclose(shin@[*r.ankle,1],ankle,atol=1e-4)
            for matrix in (thigh,shin,paw):
                np.testing.assert_allclose(matrix[:,:2].T@matrix[:,:2],np.eye(2),atol=1e-6)

    def test_paw_keeps_its_painted_area_instead_of_retracting(self):
        r=self.rig
        reference=r.near[171:180,72:105,3]
        for t in np.linspace(0,1,61):
            frame=r.near_at(t)
            inverse=cv2.invertAffineTransform(r.matrices(t)[2])
            aligned=cv2.warpAffine(frame,inverse,(192,192),flags=cv2.INTER_LINEAR)
            area=aligned[171:180,72:105,3].sum()/reference.sum()
            self.assertGreater(area,.95,f'paw collapsed at {t}: {area}')
            self.assertLess(area,1.05,f'paw enlarged at {t}: {area}')

    def test_support_is_revealed_by_occlusion_only(self):
        r=self.rig
        fixed=r.support.copy()
        torso=r.torso(self.standing)
        foot=np.s_[168:181,94:124]
        visible=[]
        for t in np.linspace(0,.52,61):
            near=r.near_at(t)
            alpha=r.support[:,:,3]/255*(1-torso[:,:,3]/255)*(1-near[:,:,3]/255)
            visible.append(float(alpha[foot].sum()))
            combined=r.compose_clean(torso,t)
            exposed=(near[:,:,3]==0)&(torso[:,:,3]==0)&(fixed[:,:,3]>0)
            np.testing.assert_array_equal(combined[exposed],fixed[exposed])
            np.testing.assert_array_equal(r.support,fixed)
        self.assertGreater(visible[-1],visible[0]*1.2)
        self.assertGreaterEqual(min(np.diff(visible)),-.5,'support visibility is not coordinated with leg lift')

    def test_old_painted_feet_are_absent_from_torso_layer(self):
        self.assertEqual(float(self.rig.torso(self.standing)[170:185,48:124,3].max()),0.)


class RefinedLimbChecks(RearLegChecks):
    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        cls.rig=RefinedGroundedLimbs(cls.standing)

    def test_support_is_revealed_by_occlusion_only(self):
        r=self.rig
        fixed=r.support.copy()
        visible=[]
        for t in np.linspace(0,.52,61):
            near=r.near_at(t)
            combined=r.compose_clean(np.zeros_like(fixed),t)
            exposed=(near[:,:,3]==0)&(fixed[:,:,3]>0)
            np.testing.assert_array_equal(combined[exposed],fixed[exposed])
            np.testing.assert_array_equal(r.support,fixed)
            # Check the planted foot, not the thigh: a bending knee can
            # legitimately change occlusion over the upper leg separately.
            visible.append(float((fixed[:,:,3]/255*(1-near[:,:,3]/255))[168:181,94:124].sum()))
        self.assertGreater(visible[-1]-visible[0],2.,'near leg failed to uncover the far leg')
        self.assertGreaterEqual(min(np.diff(visible)),-.1)

    def test_rest_and_grounded_near_toes_keep_the_authored_ground_line(self):
        for t in (0.,1.):
            alpha=self.rig.near_at(t)[:,:,3]
            yy,xx=np.where(alpha>60)
            self.assertEqual(int(yy.max()),179)
            if t==1.:
                self.assertEqual(int(xx[yy>=yy.max()-3].max()),90)


if __name__=='__main__':
    unittest.main()
