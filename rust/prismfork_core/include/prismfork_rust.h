#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct PfByteBuffer {
    uint8_t* ptr;
    size_t len;
    size_t cap;
} PfByteBuffer;

void pf_free_buffer(PfByteBuffer buf);

void pf_murmur2_four_bytes(const uint8_t* data, uint32_t* h, uint32_t* len);

bool pf_gzip_unzip(const uint8_t* data, size_t len, PfByteBuffer* out);
bool pf_gzip_zip(const uint8_t* data, size_t len, PfByteBuffer* out);
bool pf_qdcss_parse(const uint8_t* css, size_t len, PfByteBuffer* out);

bool pf_bedrock_canonical_version_key(const uint8_t* version, size_t version_len, const uint8_t* channel, size_t channel_len, PfByteBuffer* out);
bool pf_bedrock_parse_gdk_catalog(const uint8_t* json, size_t len, PfByteBuffer* out);
bool pf_bedrock_parse_uwp_catalog(const uint8_t* json, size_t len, PfByteBuffer* out);
bool pf_bedrock_scan_winrt_packages(PfByteBuffer* out);
bool pf_bedrock_parse_manifest_app_id(const uint8_t* xml, size_t len, PfByteBuffer* out, PfByteBuffer* err_out);
bool pf_bedrock_find_running_pids(const uint8_t* install_dir, size_t len, PfByteBuffer* out);
bool pf_bedrock_activate_application(const uint8_t* aumid, size_t aumid_len, const uint8_t* args, size_t args_len, uint32_t* pid_out, PfByteBuffer* err_out);
bool pf_bedrock_query_aumid_by_family(const uint8_t* family, size_t len, PfByteBuffer* out);

bool pf_updater_parse_github_release(const uint8_t* json, size_t len, const uint8_t* current_version, size_t current_len, PfByteBuffer* out);

bool pf_anonymize_log(const uint8_t* input, size_t len, PfByteBuffer* out);
bool pf_diagnose_crash(const uint8_t* input, size_t len, PfByteBuffer* out);
bool pf_bedrock_read_pe_machine(const uint8_t* data, size_t len, uint16_t* out_machine);
bool pf_bedrock_parse_pack_manifest_kind(const uint8_t* json, size_t len, PfByteBuffer* out);
bool pf_bedrock_strip_channel_prefix(const uint8_t* input, size_t len, PfByteBuffer* out);
bool pf_bedrock_compare_versions(const uint8_t* a, size_t a_len, const uint8_t* b, size_t b_len, int32_t unpack_threshold, int32_t* out_cmp);
bool pf_bedrock_sanitize_folder_segment(const uint8_t* input, size_t len, PfByteBuffer* out);
bool pf_bedrock_build_wu_soap_request(const uint8_t* update_id, size_t update_id_len, const uint8_t* endpoint, size_t endpoint_len, const uint8_t* message_id, size_t message_id_len, const uint8_t* created, size_t created_len, const uint8_t* expires, size_t expires_len, PfByteBuffer* out);
bool pf_bedrock_parse_wu_location(const uint8_t* xml, size_t len, PfByteBuffer* out);
bool pf_bedrock_select_bundle_payload_appx(const uint8_t* xml, size_t len, PfByteBuffer* out);
bool pf_cmdline_split_args(const uint8_t* input, size_t len, PfByteBuffer* out);
bool pf_cmdline_expand_variables(const uint8_t* input, size_t input_len, const uint8_t* vars_json, size_t vars_len, PfByteBuffer* out);
bool pf_cmdline_quote(const uint8_t* input, size_t len, PfByteBuffer* out);
bool pf_gradle_parse(const uint8_t* input, size_t len, PfByteBuffer* out);
bool pf_gradle_to_path(const uint8_t* input, size_t len, PfByteBuffer* out);
bool pf_ini_parse(const uint8_t* input, size_t len, PfByteBuffer* out);
bool pf_version_parse_sections(const uint8_t* input, size_t len, PfByteBuffer* out);
bool pf_version_compare(const uint8_t* a, size_t a_len, const uint8_t* b, size_t b_len, int32_t* out_cmp);
bool pf_is_safe_relative_archive_path(const uint8_t* input, size_t len);
bool pf_java_version_parse(const uint8_t* input, size_t len, PfByteBuffer* out);
bool pf_java_version_compare(const uint8_t* a, size_t a_len, const uint8_t* b, size_t b_len, int32_t* out_cmp);
bool pf_log_parse_event(const uint8_t* input, size_t len, PfByteBuffer* out);
bool pf_natural_compare(const uint8_t* a, size_t a_len, const uint8_t* b, size_t b_len, bool case_sensitive, int32_t* out_cmp);
bool pf_human_readable_file_size(double bytes, bool use_si, size_t decimals, PfByteBuffer* out);
bool pf_rule_normalize_json(const uint8_t* input, size_t len, PfByteBuffer* out);
bool pf_auth_parse_token(const uint8_t* input, size_t len, PfByteBuffer* out);
bool pf_modplatform_normalize_url(const uint8_t* input, size_t len, PfByteBuffer* out);
bool pf_meta_parse_index(const uint8_t* input, size_t len, PfByteBuffer* out);
bool pf_mc_version_parse_summary(const uint8_t* input, size_t len, PfByteBuffer* out);

#ifdef __cplusplus
}
#endif
