#ifndef KUROBOX_MAC_BRIDGE_H
#define KUROBOX_MAC_BRIDGE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
    float aesthetic_score;
    bool is_utility;
    bool has_barcode;
    float *feature_vec_ptr;
    size_t feature_vec_len;
    char *labels_json_ptr;
    char *ocr_text_ptr;
    int32_t status_code;
} VisionAnalysisResult;

typedef struct {
    float face_quality;
    bool has_face;
    bool has_closed_eye;
    bool has_smile;
    int32_t status_code;
} FaceAnalysisResult;

#ifdef __cplusplus
}
#endif

#endif // KUROBOX_MAC_BRIDGE_H
