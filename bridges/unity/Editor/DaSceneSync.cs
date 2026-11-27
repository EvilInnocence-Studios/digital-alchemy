using System;
using System.Collections.Generic;
using UnityEditor;
using UnityEngine;
using UnityEngine.Rendering;

namespace DigitalAlchemy.Editor
{
    /// <summary>
    /// Non-destructive Scene IR -> Unity Editor Hierarchy synchronization.
    /// Handles LH basis/winding conversion, multi-submesh Mesh building, Material slot reuse,
    /// InstanceBatch spawning, and DaProvenance tagging.
    /// </summary>
    public static class DaSceneSync
    {
        [Serializable]
        private class SceneManifestDto
        {
            public string content_hash;
            public MaterialDto[] materials;
            public NodeDto[] nodes;
            public MeshSummaryDto[] meshes;
            public InstanceBatchDto[] instance_batches;
        }

        [Serializable]
        private class MaterialDto
        {
            public string slot_name;
            public float[] base_color;
            public float metallic;
            public float roughness;
        }

        [Serializable]
        private class TransformDto
        {
            public float[] translation;
            public float[] rotation_xyzw;
            public float[] scale;
        }

        [Serializable]
        private class NodeDto
        {
            public string id;
            public int parent = -1;
            public string name;
            public TransformDto transform;
            // Raw JSON payload parsed via simple helper in SceneManifestDto.
            public string payload_kind;
            public int payload_index = -1;
        }

        [Serializable]
        private class MeshSummaryDto
        {
            public string id;
            public string[] uv_set_names;
            public string[] vertex_color_names;
        }

        [Serializable]
        private class InstanceBatchDto
        {
            public string id;
            public int count;
            public int mesh_index = -1;
        }

        public static GameObject Sync(string graphId, DaExecResult result)
        {
            string manifestJson = result.SceneManifestJson();
            var manifest = ParseManifest(manifestJson);

            string rootName = $"DA_{graphId}";
            GameObject root = GameObject.Find(rootName);
            if (root == null)
            {
                root = new GameObject(rootName);
                Undo.RegisterCreatedObjectUndo(root, $"Create {rootName}");
            }

            // Index existing managed children for non-destructive updates.
            var existing = new Dictionary<string, GameObject>();
            foreach (var prov in root.GetComponentsInChildren<DaProvenance>(true))
            {
                if (!string.IsNullOrEmpty(prov.nodeId))
                    existing[prov.nodeId] = prov.gameObject;
            }
            var touched = new HashSet<string>();

            // 1. Resolve Materials (reuse existing project materials matching slot_name).
            var materials = new Material[manifest.materials.Length];
            for (int i = 0; i < manifest.materials.Length; i++)
                materials[i] = ResolveOrCreateMaterial(manifest.materials[i]);

            // 2. Build Unity Meshes with LH winding flip and per-material submeshes.
            var unityMeshes = new Mesh[manifest.meshes.Length];
            var meshMaterialLists = new Material[manifest.meshes.Length][];
            for (int i = 0; i < manifest.meshes.Length; i++)
            {
                (unityMeshes[i], meshMaterialLists[i]) = BuildUnityMesh(
                    result, (uint)i, manifest.meshes[i], materials);
            }

            // 3. Create / update SceneNode GameObjects.
            var nodeObjs = new GameObject[manifest.nodes.Length];
            for (int i = 0; i < manifest.nodes.Length; i++)
            {
                NodeDto n = manifest.nodes[i];
                if (!existing.TryGetValue(n.id, out GameObject go))
                {
                    go = new GameObject(n.name);
                }
                else
                {
                    go.name = n.name;
                }

                var prov = go.GetComponent<DaProvenance>() ?? go.AddComponent<DaProvenance>();
                prov.graphId = graphId;
                prov.nodeId = n.id;
                prov.contentHash = manifest.content_hash;

                ApplyTransform(go.transform, n.transform);

                if (n.payload_kind == "mesh" && n.payload_index >= 0 && n.payload_index < unityMeshes.Length)
                {
                    var mf = go.GetComponent<MeshFilter>() ?? go.AddComponent<MeshFilter>();
                    var mr = go.GetComponent<MeshRenderer>() ?? go.AddComponent<MeshRenderer>();
                    mf.sharedMesh = unityMeshes[n.payload_index];
                    mr.sharedMaterials = meshMaterialLists[n.payload_index];
                }

                touched.Add(n.id);
                nodeObjs[i] = go;
            }

            // Wire parent hierarchy.
            for (int i = 0; i < manifest.nodes.Length; i++)
            {
                int p = manifest.nodes[i].parent;
                Transform parentT = (p >= 0 && p < nodeObjs.Length) ? nodeObjs[p].transform : root.transform;
                nodeObjs[i].transform.SetParent(parentT, false);
            }

            // 4. Spawn InstanceBatches sharing Mesh + Material references.
            for (int i = 0; i < manifest.nodes.Length; i++)
            {
                NodeDto n = manifest.nodes[i];
                if (n.payload_kind != "instance_batch" || n.payload_index < 0) continue;

                uint batchIdx = (uint)n.payload_index;
                InstanceBatchDto batch = manifest.instance_batches[batchIdx];
                if (batch.mesh_index < 0 || batch.mesh_index >= unityMeshes.Length) continue;

                float[] translations = result.InstanceTranslations(batchIdx);
                float[] rotations = result.InstanceRotations(batchIdx);
                float[] scales = result.InstanceScales(batchIdx);

                for (int k = 0; k < batch.count; k++)
                {
                    string instId = $"{n.id}__inst_{k}";
                    if (!existing.TryGetValue(instId, out GameObject instGo))
                        instGo = new GameObject($"{batch.id}_{k}");

                    instGo.transform.SetParent(nodeObjs[i].transform, false);
                    instGo.transform.localPosition = DaBasis.ToUnityPosition(
                        translations[k * 3], translations[k * 3 + 1], translations[k * 3 + 2]);
                    instGo.transform.localRotation = DaBasis.ToUnityRotation(
                        rotations[k * 4], rotations[k * 4 + 1], rotations[k * 4 + 2], rotations[k * 4 + 3]);
                    instGo.transform.localScale = DaBasis.ToUnityScale(
                        scales[k * 3], scales[k * 3 + 1], scales[k * 3 + 2]);

                    var mf = instGo.GetComponent<MeshFilter>() ?? instGo.AddComponent<MeshFilter>();
                    var mr = instGo.GetComponent<MeshRenderer>() ?? instGo.AddComponent<MeshRenderer>();
                    mf.sharedMesh = unityMeshes[batch.mesh_index];
                    mr.sharedMaterials = meshMaterialLists[batch.mesh_index];

                    var prov = instGo.GetComponent<DaProvenance>() ?? instGo.AddComponent<DaProvenance>();
                    prov.graphId = graphId;
                    prov.nodeId = instId;
                    prov.contentHash = manifest.content_hash;

                    touched.Add(instId);
                }
            }

            // 5. Destroy stale managed GameObjects only.
            foreach (var kv in existing)
            {
                if (!touched.Contains(kv.Key) && kv.Value != null)
                    UnityEngine.Object.DestroyImmediate(kv.Value);
            }

            return root;
        }

        private static (Mesh, Material[]) BuildUnityMesh(
            DaExecResult result,
            uint meshIdx,
            MeshSummaryDto summary,
            Material[] allMaterials)
        {
            float[] rawPos = result.MeshPositions(meshIdx);
            float[] rawNorm = result.MeshNormals(meshIdx);
            int[] faceCounts = result.MeshFaceCounts(meshIdx);
            int[] faceIndices = result.MeshFaceIndices(meshIdx);
            int[] faceMats = result.MeshFaceMaterials(meshIdx);

            int vCount = rawPos.Length / 3;
            var verts = new Vector3[vCount];
            for (int i = 0; i < vCount; i++)
                verts[i] = DaBasis.ToUnityPosition(rawPos[i * 3], rawPos[i * 3 + 1], rawPos[i * 3 + 2]);

            var mesh = new Mesh { name = $"DA_{summary.id}" };
            if (vCount > 65535) mesh.indexFormat = IndexFormat.UInt32;
            mesh.vertices = verts;

            if (rawNorm.Length == rawPos.Length)
            {
                var norms = new Vector3[vCount];
                for (int i = 0; i < vCount; i++)
                    norms[i] = DaBasis.ToUnityNormal(rawNorm[i * 3], rawNorm[i * 3 + 1], rawNorm[i * 3 + 2]);
                mesh.normals = norms;
            }

            if (summary.uv_set_names != null && summary.uv_set_names.Length > 0)
            {
                float[] rawUv = result.MeshUvs(meshIdx, 0);
                if (rawUv.Length == vCount * 2)
                {
                    var uvs = new Vector2[vCount];
                    for (int i = 0; i < vCount; i++) uvs[i] = new Vector2(rawUv[i * 2], rawUv[i * 2 + 1]);
                    mesh.uv = uvs;
                }
            }

            if (summary.vertex_color_names != null && summary.vertex_color_names.Length > 0)
            {
                float[] rawCol = result.MeshVertexColors(meshIdx, 0);
                if (rawCol.Length == vCount * 4)
                {
                    var cols = new Color[vCount];
                    for (int i = 0; i < vCount; i++)
                        cols[i] = new Color(rawCol[i * 4], rawCol[i * 4 + 1], rawCol[i * 4 + 2], rawCol[i * 4 + 3]);
                    mesh.colors = cols;
                }
            }

            var submeshMap = DaBasis.TriangulateForUnity(faceCounts, faceIndices, faceMats);
            mesh.subMeshCount = submeshMap.Count;
            var usedMats = new Material[submeshMap.Count];
            int subIdx = 0;
            foreach (var kv in submeshMap)
            {
                mesh.SetTriangles(kv.Value, subIdx);
                usedMats[subIdx] = (kv.Key >= 0 && kv.Key < allMaterials.Length)
                    ? allMaterials[kv.Key]
                    : allMaterials[0];
                subIdx++;
            }

            if (rawNorm.Length != rawPos.Length) mesh.RecalculateNormals();
            mesh.RecalculateBounds();
            return (mesh, usedMats);
        }

        private static Material ResolveOrCreateMaterial(MaterialDto dto)
        {
            // Check project assets for a user-authored material matching slot_name first.
            string[] guids = AssetDatabase.FindAssets($"t:Material {dto.slot_name}");
            foreach (string guid in guids)
            {
                string path = AssetDatabase.GUIDToAssetPath(guid);
                var existing = AssetDatabase.LoadAssetAtPath<Material>(path);
                if (existing != null && existing.name == dto.slot_name)
                    return existing;
            }

            Shader shader = Shader.Find("Universal Render Pipeline/Lit")
                ?? Shader.Find("HDRP/Lit")
                ?? Shader.Find("Standard");
            var mat = new Material(shader) { name = dto.slot_name };
            Color col = (dto.base_color != null && dto.base_color.Length >= 4)
                ? new Color(dto.base_color[0], dto.base_color[1], dto.base_color[2], dto.base_color[3])
                : Color.gray;
            if (mat.HasProperty("_BaseColor")) mat.SetColor("_BaseColor", col);
            else mat.color = col;
            if (mat.HasProperty("_Metallic")) mat.SetFloat("_Metallic", dto.metallic);
            if (mat.HasProperty("_Smoothness")) mat.SetFloat("_Smoothness", 1f - dto.roughness);
            return mat;
        }

        private static void ApplyTransform(Transform t, TransformDto dto)
        {
            if (dto == null) return;
            t.localPosition = DaBasis.ToUnityPosition(dto.translation[0], dto.translation[1], dto.translation[2]);
            t.localRotation = DaBasis.ToUnityRotation(
                dto.rotation_xyzw[0], dto.rotation_xyzw[1], dto.rotation_xyzw[2], dto.rotation_xyzw[3]);
            t.localScale = DaBasis.ToUnityScale(dto.scale[0], dto.scale[1], dto.scale[2]);
        }

        private static SceneManifestDto ParseManifest(string json)
        {
            // Uses Unity's MiniJson/Newtonsoft-compatible lightweight normalization for tagged payloads.
            // Replace with Newtonsoft.Json if com.unity.nuget.newtonsoft-json is installed.
            string normalized = json
                .Replace("\"payload\":\"none\"", "\"payload_kind\":\"none\",\"payload_index\":-1")
                .Replace("\"parent\":null", "\"parent\":-1");
            normalized = System.Text.RegularExpressions.Regex.Replace(
                normalized,
                "\"payload\":\\{\"(\\w+)\":(\\d+)\\}",
                "\"payload_kind\":\"$1\",\"payload_index\":$2");
            normalized = System.Text.RegularExpressions.Regex.Replace(
                normalized,
                "\"prototype\":\\{\"mesh\":(\\d+)\\}",
                "\"mesh_index\":$1");
            return JsonUtility.FromJson<SceneManifestDto>(normalized);
        }
    }
}
