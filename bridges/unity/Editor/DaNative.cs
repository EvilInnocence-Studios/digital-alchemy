using System;
using System.Runtime.InteropServices;
using System.Text;

namespace DigitalAlchemy.Editor
{
    [StructLayout(LayoutKind.Sequential)]
    public struct DaSliceView
    {
        public IntPtr ptr;
        public UIntPtr len;
        public UIntPtr stride;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct DaBytes
    {
        public IntPtr ptr;
        public UIntPtr len;
    }

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    public delegate void DaProgressCallback(float progress, IntPtr stageUtf8, IntPtr userData);

    /// <summary>
    /// Low-level P/Invoke bindings matching crates/da-ffi/include/da_core.h (ABI v1).
    /// </summary>
    internal static class DaNativeMethods
    {
        private const string LibName = "da_ffi";

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern uint da_abi_version();

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern IntPtr da_last_error();

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern IntPtr da_engine_create(byte[] pluginDirUtf8, byte[] cacheDirUtf8);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern void da_engine_destroy(IntPtr engine);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern IntPtr da_list_plugins_json(IntPtr engine);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern IntPtr da_validate_graph_json(IntPtr engine, byte[] graphJsonUtf8);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern void da_cancel_all(IntPtr engine);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern IntPtr da_execute_graph_json(
            IntPtr engine,
            byte[] graphJsonUtf8,
            byte[] hostInputsJsonUtf8,
            byte lod,
            DaProgressCallback progressCb,
            IntPtr userData);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern IntPtr da_result_scene_manifest_json(IntPtr res);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern DaSliceView da_result_mesh_positions(IntPtr res, uint meshIdx);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern DaSliceView da_result_mesh_normals(IntPtr res, uint meshIdx);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern DaSliceView da_result_mesh_face_counts(IntPtr res, uint meshIdx);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern DaSliceView da_result_mesh_face_indices(IntPtr res, uint meshIdx);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern DaSliceView da_result_mesh_face_materials(IntPtr res, uint meshIdx);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern DaSliceView da_result_mesh_uvs(IntPtr res, uint meshIdx, uint uvSetIdx);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern DaSliceView da_result_mesh_vertex_colors(IntPtr res, uint meshIdx, uint channelIdx);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern DaSliceView da_result_heightfield_heights(IntPtr res, uint hfIdx);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern DaSliceView da_result_instance_translations(IntPtr res, uint batchIdx);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern DaSliceView da_result_instance_rotations(IntPtr res, uint batchIdx);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern DaSliceView da_result_instance_scales(IntPtr res, uint batchIdx);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern void da_result_free(IntPtr res);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern void da_string_free(IntPtr s);

        internal static byte[] ToNullTerminatedUtf8(string value)
        {
            if (value == null) return null;
            int count = Encoding.UTF8.GetByteCount(value);
            var buf = new byte[count + 1];
            Encoding.UTF8.GetBytes(value, 0, value.Length, buf, 0);
            buf[count] = 0;
            return buf;
        }

        internal static string ReadUtf8AndFree(IntPtr ptr)
        {
            if (ptr == IntPtr.Zero) return null;
            try
            {
                return Marshal.PtrToStringUTF8(ptr);
            }
            finally
            {
                da_string_free(ptr);
            }
        }

        internal static string LastError()
        {
            IntPtr p = da_last_error();
            return p == IntPtr.Zero ? "Unknown DA FFI error" : Marshal.PtrToStringUTF8(p);
        }

        internal static float[] ReadFloatArray(DaSliceView view, int componentsPerElement)
        {
            int count = checked((int)view.len) * componentsPerElement;
            if (view.ptr == IntPtr.Zero || count == 0) return Array.Empty<float>();
            var arr = new float[count];
            Marshal.Copy(view.ptr, arr, 0, count);
            return arr;
        }

        internal static int[] ReadUInt32AsIntArray(DaSliceView view)
        {
            int count = checked((int)view.len);
            if (view.ptr == IntPtr.Zero || count == 0) return Array.Empty<int>();
            var arr = new int[count];
            Marshal.Copy(view.ptr, arr, 0, count);
            return arr;
        }
    }

    public sealed class DaExecResult : IDisposable
    {
        private IntPtr _handle;

        internal DaExecResult(IntPtr handle) => _handle = handle;

        public string SceneManifestJson()
        {
            string json = DaNativeMethods.ReadUtf8AndFree(
                DaNativeMethods.da_result_scene_manifest_json(_handle));
            if (json == null) throw new InvalidOperationException(DaNativeMethods.LastError());
            return json;
        }

        public float[] MeshPositions(uint meshIdx) =>
            DaNativeMethods.ReadFloatArray(DaNativeMethods.da_result_mesh_positions(_handle, meshIdx), 3);

        public float[] MeshNormals(uint meshIdx) =>
            DaNativeMethods.ReadFloatArray(DaNativeMethods.da_result_mesh_normals(_handle, meshIdx), 3);

        public int[] MeshFaceCounts(uint meshIdx) =>
            DaNativeMethods.ReadUInt32AsIntArray(DaNativeMethods.da_result_mesh_face_counts(_handle, meshIdx));

        public int[] MeshFaceIndices(uint meshIdx) =>
            DaNativeMethods.ReadUInt32AsIntArray(DaNativeMethods.da_result_mesh_face_indices(_handle, meshIdx));

        public int[] MeshFaceMaterials(uint meshIdx) =>
            DaNativeMethods.ReadUInt32AsIntArray(DaNativeMethods.da_result_mesh_face_materials(_handle, meshIdx));

        public float[] MeshUvs(uint meshIdx, uint uvSetIdx = 0) =>
            DaNativeMethods.ReadFloatArray(DaNativeMethods.da_result_mesh_uvs(_handle, meshIdx, uvSetIdx), 2);

        public float[] MeshVertexColors(uint meshIdx, uint channelIdx = 0) =>
            DaNativeMethods.ReadFloatArray(DaNativeMethods.da_result_mesh_vertex_colors(_handle, meshIdx, channelIdx), 4);

        public float[] HeightfieldHeights(uint hfIdx) =>
            DaNativeMethods.ReadFloatArray(DaNativeMethods.da_result_heightfield_heights(_handle, hfIdx), 1);

        public float[] InstanceTranslations(uint batchIdx) =>
            DaNativeMethods.ReadFloatArray(DaNativeMethods.da_result_instance_translations(_handle, batchIdx), 3);

        public float[] InstanceRotations(uint batchIdx) =>
            DaNativeMethods.ReadFloatArray(DaNativeMethods.da_result_instance_rotations(_handle, batchIdx), 4);

        public float[] InstanceScales(uint batchIdx) =>
            DaNativeMethods.ReadFloatArray(DaNativeMethods.da_result_instance_scales(_handle, batchIdx), 3);

        public void Dispose()
        {
            if (_handle != IntPtr.Zero)
            {
                DaNativeMethods.da_result_free(_handle);
                _handle = IntPtr.Zero;
            }
            GC.SuppressFinalize(this);
        }

        ~DaExecResult() => Dispose();
    }

    public sealed class DaEngineClient : IDisposable
    {
        private IntPtr _handle;

        public DaEngineClient()
        {
            uint abi = DaNativeMethods.da_abi_version();
            if (abi != 1)
                throw new InvalidOperationException($"Unsupported da_ffi ABI version {abi}; expected 1.");

            _handle = DaNativeMethods.da_engine_create(null, null);
            if (_handle == IntPtr.Zero)
                throw new InvalidOperationException(DaNativeMethods.LastError());
        }

        public string ListPluginsJson()
        {
            string json = DaNativeMethods.ReadUtf8AndFree(DaNativeMethods.da_list_plugins_json(_handle));
            if (json == null) throw new InvalidOperationException(DaNativeMethods.LastError());
            return json;
        }

        public string ValidateGraphJson(string graphJson)
        {
            string json = DaNativeMethods.ReadUtf8AndFree(
                DaNativeMethods.da_validate_graph_json(_handle, DaNativeMethods.ToNullTerminatedUtf8(graphJson)));
            if (json == null) throw new InvalidOperationException(DaNativeMethods.LastError());
            return json;
        }

        public DaExecResult ExecuteGraphJson(
            string graphJson,
            string hostInputsJson = null,
            byte lod = 0,
            DaProgressCallback progressCb = null)
        {
            IntPtr res = DaNativeMethods.da_execute_graph_json(
                _handle,
                DaNativeMethods.ToNullTerminatedUtf8(graphJson),
                DaNativeMethods.ToNullTerminatedUtf8(hostInputsJson),
                lod,
                progressCb,
                IntPtr.Zero);
            if (res == IntPtr.Zero)
                throw new InvalidOperationException(DaNativeMethods.LastError());
            return new DaExecResult(res);
        }

        public void CancelAll()
        {
            if (_handle != IntPtr.Zero) DaNativeMethods.da_cancel_all(_handle);
        }

        public void Dispose()
        {
            if (_handle != IntPtr.Zero)
            {
                DaNativeMethods.da_engine_destroy(_handle);
                _handle = IntPtr.Zero;
            }
            GC.SuppressFinalize(this);
        }

        ~DaEngineClient() => Dispose();
    }
}
