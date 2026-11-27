/* Auto-synchronized C ABI header for da_ffi (ABI v1) */
#ifndef DA_CORE_H
#define DA_CORE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct DaEngineHandle DaEngineHandle;
typedef struct DaExecResultHandle DaExecResultHandle;

typedef struct {
    const void* ptr;
    size_t len;
    size_t stride;
} DaSliceView;

typedef struct {
    uint8_t* ptr;
    size_t len;
} DaBytes;

typedef void (*DaProgressFn)(float progress_0_to_1, const char* stage_utf8, void* user_data);

uint32_t             da_abi_version(void);
const char*          da_last_error(void);

DaEngineHandle*     da_engine_create(const char* plugin_dir_utf8, const char* cache_dir_utf8);
void                 da_engine_destroy(DaEngineHandle* engine);

char*                da_list_plugins_json(const DaEngineHandle* engine);
char*                da_get_plugin_manifest_json(const DaEngineHandle* engine, const char* plugin_id);
char*                da_validate_graph_json(const DaEngineHandle* engine, const char* graph_json);

void                 da_cancel_all(const DaEngineHandle* engine);
DaExecResultHandle* da_execute_graph_json(
                         DaEngineHandle* engine,
                         const char* graph_json,
                         const char* host_inputs_json,
                         uint8_t lod,
                         DaProgressFn progress_cb,
                         void* user_data
                     );

char*                da_result_scene_manifest_json(const DaExecResultHandle* res);

DaSliceView         da_result_mesh_positions(const DaExecResultHandle* res, uint32_t mesh_idx);
DaSliceView         da_result_mesh_normals(const DaExecResultHandle* res, uint32_t mesh_idx);
DaSliceView         da_result_mesh_face_counts(const DaExecResultHandle* res, uint32_t mesh_idx);
DaSliceView         da_result_mesh_face_indices(const DaExecResultHandle* res, uint32_t mesh_idx);
DaSliceView         da_result_mesh_face_materials(const DaExecResultHandle* res, uint32_t mesh_idx);
DaSliceView         da_result_mesh_uvs(const DaExecResultHandle* res, uint32_t mesh_idx, uint32_t uv_set_idx);
DaSliceView         da_result_mesh_vertex_colors(const DaExecResultHandle* res, uint32_t mesh_idx, uint32_t channel_idx);

DaSliceView         da_result_heightfield_heights(const DaExecResultHandle* res, uint32_t hf_idx);

DaSliceView         da_result_instance_translations(const DaExecResultHandle* res, uint32_t batch_idx);
DaSliceView         da_result_instance_rotations(const DaExecResultHandle* res, uint32_t batch_idx);
DaSliceView         da_result_instance_scales(const DaExecResultHandle* res, uint32_t batch_idx);

DaBytes             da_result_export_glb(const DaExecResultHandle* res);
char*                da_result_export_obj(const DaExecResultHandle* res);
char*                da_result_export_duf(const DaExecResultHandle* res, const char* scene_title);
char*                da_result_export_usda(const DaExecResultHandle* res, const char* scene_name);

void                 da_result_free(DaExecResultHandle* res);
void                 da_string_free(char* s);
void                 da_bytes_free(DaBytes bytes);

#ifdef __cplusplus
}
#endif

#endif /* DA_CORE_H */
