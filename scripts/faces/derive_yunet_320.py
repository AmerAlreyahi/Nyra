# SPDX-License-Identifier: GPL-3.0-or-later
"""Derives the faces pack's YuNet file: OpenCV Zoo's face_detection_yunet_2023mar.onnx (MIT) with a
static 320 x 320 input (the graph stores 640 x 640 shapes that stop tract at any other size).
Usage: derive_yunet_320.py <in.onnx> <out.onnx>   (needs `pip install onnx`)"""
import sys

import onnx
from onnx import TensorProto, helper, shape_inference

SIDE = 320
src, dst = sys.argv[1:3]
m = onnx.load(src)
del m.graph.value_info[:]
m.graph.input[0].type.tensor_type.shape.CopyFrom(
    helper.make_tensor_value_info("input", TensorProto.FLOAT, [1, 3, SIDE, SIDE]).type.tensor_type.shape
)
for o in m.graph.output:
    stride = int(o.name.rsplit("_", 1)[1])
    dims = o.type.tensor_type.shape.dim
    dims[0].dim_value = 1
    dims[1].dim_value = (SIDE // stride) ** 2
m = shape_inference.infer_shapes(m)
onnx.save(m, dst)
