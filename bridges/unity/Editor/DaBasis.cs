using System.Collections.Generic;
using UnityEngine;

namespace DigitalAlchemy.Editor
{
    /// <summary>
    /// Canonical RH Y-Up Meters <-> Unity LH Y-Up Meters conversion.
    /// Negates Z and reverses polygon winding to preserve front-facing CW triangles in Unity.
    /// </summary>
    public static class DaBasis
    {
        public static Vector3 ToUnityPosition(float x, float y, float z) => new Vector3(x, y, -z);

        public static Vector3 ToUnityNormal(float x, float y, float z) => new Vector3(x, y, -z);

        public static Quaternion ToUnityRotation(float qx, float qy, float qz, float qw) =>
            new Quaternion(-qx, -qy, qz, qw);

        public static Vector3 ToUnityScale(float sx, float sy, float sz) => new Vector3(sx, sy, sz);

        public static float[] FromUnityPosition(Vector3 p) => new[] { p.x, p.y, -p.z };

        /// <summary>
        /// Fan-triangulates canonical CCW polygons into Unity LH CW submesh triangle lists
        /// grouped by material slot index.
        /// </summary>
        public static Dictionary<int, List<int>> TriangulateForUnity(
            int[] faceCounts,
            int[] faceIndices,
            int[] faceMaterials)
        {
            var submeshes = new Dictionary<int, List<int>>();
            int corner = 0;

            for (int f = 0; f < faceCounts.Length; f++)
            {
                int c = faceCounts[f];
                int matIdx = (faceMaterials != null && f < faceMaterials.Length) ? faceMaterials[f] : 0;
                if (!submeshes.TryGetValue(matIdx, out var tris))
                {
                    tris = new List<int>();
                    submeshes[matIdx] = tris;
                }

                if (c >= 3 && corner + c <= faceIndices.Length)
                {
                    int i0 = faceIndices[corner];
                    for (int k = 1; k < c - 1; k++)
                    {
                        // Reverse corner order (i0, i_{k+1}, i_k) for LH winding flip.
                        tris.Add(i0);
                        tris.Add(faceIndices[corner + k + 1]);
                        tris.Add(faceIndices[corner + k]);
                    }
                }
                corner += c;
            }

            return submeshes;
        }
    }
}
