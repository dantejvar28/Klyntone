/*
 * Minimal VST2.4 test plugin.
 *
 * This intentionally implements the VeSTige-style AEffect layout directly
 * instead of depending on the Steinberg SDK.  The build script compiles this
 * file several times with different defines:
 *
 *   (default)          stereo effect, processReplacing
 *   MOCK_INSTRUMENT    stereo instrument, zero inputs
 *   MOCK_ONLY_MAIN     only exports the legacy `main` entry point
 *   MOCK_NO_REPLACING  no processReplacing, exercises the `process` fallback
 *   MOCK_NO_ENTRY      no VST2 entry point at all
 */

#include <stdint.h>
#include <stdlib.h>
#include <string.h>

typedef struct AEffect AEffect;
typedef intptr_t (*AudioMasterCallback)(AEffect*, int32_t, int32_t, intptr_t, void*, float);
typedef intptr_t (*AEffectDispatcherProc)(AEffect*, int32_t, int32_t, intptr_t, void*, float);
typedef void (*AEffectProcessProc)(AEffect*, const float**, float**, int32_t);
typedef void (*AEffectProcessDoubleProc)(AEffect*, const double**, double**, int32_t);
typedef void (*AEffectSetParameterProc)(AEffect*, int32_t, float);
typedef float (*AEffectGetParameterProc)(AEffect*, int32_t);

struct AEffect {
    int32_t magic;
    AEffectDispatcherProc dispatcher;
    AEffectProcessProc process;
    AEffectSetParameterProc setParameter;
    AEffectGetParameterProc getParameter;
    int32_t numPrograms;
    int32_t numParams;
    int32_t numInputs;
    int32_t numOutputs;
    int32_t flags;
    intptr_t ptr1;
    intptr_t ptr2;
    int32_t initialDelay;
    int32_t empty2a;
    int32_t empty2b;
    float unknownFloat;
    void* object;
    void* user;
    int32_t uniqueID;
    int32_t version;
    AEffectProcessProc processReplacing;
    AEffectProcessDoubleProc processDoubleReplacing;
    char future[56];
};

typedef struct {
    int16_t top;
    int16_t left;
    int16_t bottom;
    int16_t right;
} ERect;

typedef struct {
    int32_t magic;
    float gain;
    int32_t midi_events;
    int32_t last_delta;
    float sample_rate;
} MockChunk;

typedef struct {
    AEffect effect;
    AudioMasterCallback callback;
    float gain;
    int32_t midi_events;
    int32_t last_delta;
    float sample_rate;
    int32_t block_size;
    int32_t idle_count;
    int32_t editor_open;
    void* editor_parent;
    ERect editor_rect;
    char name[64];
    MockChunk chunk;
} MockPlugin;

/* VST2 constants used by this mock. */
#define EFFECT_MAGIC 0x56737450
#define EFFECT_FLAG_HAS_EDITOR 0x00000001
#define EFFECT_FLAG_CAN_REPLACING 0x00000010
#define EFFECT_FLAG_PROGRAM_CHUNKS 0x00000020
#define EFFECT_FLAG_IS_SYNTH 0x00000100

#define OP_OPEN 0
#define OP_CLOSE 1
#define OP_SET_PROGRAM 2
#define OP_GET_PROGRAM 3
#define OP_GET_PROGRAM_NAME 5
#define OP_GET_PARAM_NAME 8
#define OP_GET_PARAM_LABEL 6
#define OP_GET_PARAM_DISPLAY 7
#define OP_SET_SAMPLE_RATE 10
#define OP_SET_BLOCK_SIZE 11
#define OP_MAINS_CHANGED 12
#define OP_EDIT_GET_RECT 13
#define OP_EDIT_OPEN 14
#define OP_EDIT_CLOSE 15
#define OP_EDIT_IDLE 19
#define OP_GET_CHUNK 23
#define OP_SET_CHUNK 24
#define OP_PROCESS_EVENTS 25
#define OP_GET_PLUG_CATEGORY 35
#define OP_GET_EFFECT_NAME 45
#define OP_GET_VENDOR_STRING 47
#define OP_GET_PRODUCT_STRING 48
#define OP_GET_VENDOR_VERSION 49
#define OP_CAN_DO 51
#define OP_GET_VST_VERSION 58
#define OP_START_PROCESS 71
#define OP_STOP_PROCESS 72

#define HOST_VERSION 1
#define HOST_AUTOMATE 0
#define HOST_GET_TIME 7
#define HOST_IO_CHANGED 13
#define HOST_GET_SAMPLE_RATE 16
#define HOST_GET_BLOCK_SIZE 17
#define HOST_GET_CURRENT_PROCESS_LEVEL 23
#define HOST_GET_VENDOR_STRING 32
#define HOST_GET_VENDOR_VERSION 34
#define HOST_CAN_DO 37
#define HOST_UPDATE_DISPLAY 42

typedef struct {
    int32_t num_events;
    intptr_t reserved;
    void* events[2];
} MockVstEvents;

typedef struct {
    int32_t type;
    int32_t byte_size;
    int32_t delta_frames;
    int32_t flags;
    int32_t note_length;
    int32_t note_offset;
    uint8_t midi_data[4];
    int8_t detune;
    uint8_t note_off_velocity;
    uint8_t reserved1;
    uint8_t reserved2;
} MockVstMidiEvent;

static void set_string(char* dst, size_t capacity, const char* src) {
    size_t length;
    if (capacity == 0) {
        return;
    }
    length = strlen(src);
    if (length >= capacity) {
        length = capacity - 1;
    }
    memcpy(dst, src, length);
    dst[length] = '\0';
}

static void fill_chunk(MockPlugin* plugin) {
    plugin->chunk.magic = 0x4d4f434b; /* 'MOCK' */
    plugin->chunk.gain = plugin->gain;
    plugin->chunk.midi_events = plugin->midi_events;
    plugin->chunk.last_delta = plugin->last_delta;
    plugin->chunk.sample_rate = plugin->sample_rate;
}

static void check_host(MockPlugin* plugin) {
    int ok = plugin->callback != NULL;
    char vendor[64];
    void* time_info;

    if (ok) {
        ok = plugin->callback(&plugin->effect, HOST_VERSION, 0, 0, NULL, 0) == 2400;
    }
    if (ok) {
        ok = plugin->callback(&plugin->effect, HOST_GET_SAMPLE_RATE, 0, 0, NULL, 0) == 44100;
    }
    if (ok) {
        ok = plugin->callback(&plugin->effect, HOST_GET_BLOCK_SIZE, 0, 0, NULL, 0) == 1024;
    }
    if (ok) {
        ok = plugin->callback(&plugin->effect, HOST_GET_CURRENT_PROCESS_LEVEL, 0, 0, NULL, 0) == 2;
    }

    memset(vendor, 0, sizeof(vendor));
    if (ok) {
        ok = plugin->callback(&plugin->effect, HOST_GET_VENDOR_STRING, 0, 0, vendor, 0) == 1
            && vendor[0] != '\0';
    }
    if (ok) {
        ok = plugin->callback(&plugin->effect, HOST_GET_VENDOR_VERSION, 0, 0, NULL, 0) > 0;
    }
    if (ok) {
        ok = plugin->callback(
                 &plugin->effect,
                 HOST_CAN_DO,
                 0,
                 0,
                 (void*)"receiveVstMidiEvent",
                 0)
            == 1;
    }
    if (ok) {
        ok = plugin->callback(
                 &plugin->effect,
                 HOST_CAN_DO,
                 0,
                 0,
                 (void*)"supplyVstEvents",
                 0)
            == 1;
    }
    if (ok) {
        time_info = (void*)(intptr_t)plugin->callback(
            &plugin->effect, HOST_GET_TIME, 0, 0, NULL, 0);
        ok = time_info != NULL;
    }

    if (ok) {
        plugin->callback(&plugin->effect, HOST_AUTOMATE, 0, 0, NULL, 0.5f);
        plugin->callback(&plugin->effect, HOST_UPDATE_DISPLAY, 0, 0, NULL, 0);
        plugin->callback(&plugin->effect, HOST_IO_CHANGED, 0, 0, NULL, 0);
    }

    set_string(plugin->name, sizeof(plugin->name),
               ok ? "Klyntone Mock" : "Host callback broken");
}

static void mock_process_replacing(
    AEffect* effect,
    const float** inputs,
    float** outputs,
    int32_t frames) {
    MockPlugin* plugin = (MockPlugin*)effect->object;
    int32_t channel;
    int32_t frame;

    for (channel = 0; channel < effect->numOutputs; ++channel) {
        float* output = outputs == NULL ? NULL : outputs[channel];
        if (output == NULL) {
            continue;
        }

        if (effect->numInputs > 0 && inputs != NULL && inputs[channel % effect->numInputs] != NULL) {
            const float* input = inputs[channel % effect->numInputs];
            for (frame = 0; frame < frames; ++frame) {
                output[frame] = input[frame] * plugin->gain;
            }
        } else {
            float tone = 0.125f * (float)(channel + 1) * plugin->gain;
            for (frame = 0; frame < frames; ++frame) {
                output[frame] = tone;
            }
        }
    }
}

static void mock_process(
    AEffect* effect,
    const float** inputs,
    float** outputs,
    int32_t frames) {
    MockPlugin* plugin = (MockPlugin*)effect->object;
    int32_t channel;
    int32_t frame;

    for (channel = 0; channel < effect->numOutputs; ++channel) {
        float* output = outputs == NULL ? NULL : outputs[channel];
        if (output == NULL) {
            continue;
        }

        if (effect->numInputs > 0 && inputs != NULL && inputs[channel % effect->numInputs] != NULL) {
            const float* input = inputs[channel % effect->numInputs];
            for (frame = 0; frame < frames; ++frame) {
                output[frame] += input[frame] * plugin->gain;
            }
        } else {
            float tone = 0.125f * (float)(channel + 1) * plugin->gain;
            for (frame = 0; frame < frames; ++frame) {
                output[frame] += tone;
            }
        }
    }
}

static intptr_t mock_dispatcher(
    AEffect* effect,
    int32_t opcode,
    int32_t index,
    intptr_t value,
    void* ptr,
    float opt) {
    MockPlugin* plugin = (MockPlugin*)effect->object;

    (void)opt;

    switch (opcode) {
    case OP_OPEN:
        check_host(plugin);
        return 0;

    case OP_CLOSE:
        free(plugin);
        return 0;

    case OP_SET_PROGRAM:
    case OP_GET_PROGRAM:
        return 0;

    case OP_GET_PROGRAM_NAME:
        if (ptr != NULL) {
            set_string((char*)ptr, 64, "Default");
        }
        return 0;

    case OP_SET_SAMPLE_RATE:
        plugin->sample_rate = (float)value;
        return 0;

    case OP_SET_BLOCK_SIZE:
        plugin->block_size = (int32_t)value;
        return 0;

    case OP_MAINS_CHANGED:
        return 0;

    case OP_EDIT_GET_RECT:
        if (ptr != NULL) {
            *(ERect**)ptr = &plugin->editor_rect;
        }
        return 1;

    case OP_EDIT_OPEN:
        if (ptr == NULL) {
            return 0;
        }
        plugin->editor_parent = ptr;
        plugin->editor_open = 1;
        return 1;

    case OP_EDIT_CLOSE:
        plugin->editor_open = 0;
        return 0;

    case OP_EDIT_IDLE:
        ++plugin->idle_count;
        return 0;

    case OP_GET_CHUNK:
        if (ptr == NULL) {
            return 0;
        }
        fill_chunk(plugin);
        *(void**)ptr = &plugin->chunk;
        return (intptr_t)sizeof(plugin->chunk);

    case OP_SET_CHUNK:
        if (ptr == NULL || value < (intptr_t)sizeof(MockChunk)) {
            return 0;
        }
        memcpy(&plugin->chunk, ptr, sizeof(MockChunk));
        if (plugin->chunk.magic == 0x4d4f434b) {
            plugin->gain = plugin->chunk.gain;
            plugin->midi_events = plugin->chunk.midi_events;
            plugin->last_delta = plugin->chunk.last_delta;
            plugin->sample_rate = plugin->chunk.sample_rate;
        }
        return 1;

    case OP_PROCESS_EVENTS:
        if (ptr != NULL) {
            MockVstEvents* events = (MockVstEvents*)ptr;
            if (events->num_events > 0) {
                MockVstMidiEvent* midi = (MockVstMidiEvent*)events->events[0];
                plugin->midi_events += events->num_events;
                if (midi != NULL) {
                    plugin->last_delta = midi->delta_frames;
                }
            }
        }
        return 1;

    case OP_GET_PLUG_CATEGORY:
#ifdef MOCK_INSTRUMENT
        return 2; /* kPlugCategSynth */
#else
        return 1; /* kPlugCategEffect */
#endif

    case OP_GET_EFFECT_NAME:
        if (ptr != NULL) {
            set_string((char*)ptr, 64, plugin->name);
        }
        return 0;

    case OP_GET_VENDOR_STRING:
        if (ptr != NULL) {
            set_string((char*)ptr, 64, "Klyntone Tests");
        }
        return 0;

    case OP_GET_PRODUCT_STRING:
        if (ptr != NULL) {
            set_string((char*)ptr, 64, "Mock VST2");
        }
        return 0;

    case OP_GET_VENDOR_VERSION:
        return 1;

    case OP_GET_VST_VERSION:
        return 2400;

    case OP_CAN_DO:
        if (ptr != NULL) {
            if (strcmp((const char*)ptr, "receiveVstMidiEvent") == 0
                || strcmp((const char*)ptr, "sendVstMidiEvent") == 0) {
                return 1;
            }
        }
        return 0;

    case OP_START_PROCESS:
    case OP_STOP_PROCESS:
        return 0;

    case OP_GET_PARAM_NAME:
        if (ptr != NULL && index == 0) {
            set_string((char*)ptr, 64, "Gain");
        }
        return 0;

    case OP_GET_PARAM_LABEL:
        if (ptr != NULL && index == 0) {
            set_string((char*)ptr, 64, "x");
        }
        return 0;

    case OP_GET_PARAM_DISPLAY:
        if (ptr != NULL && index == 0) {
            char text[32];
            int length = 0;
            float scaled = plugin->gain * 100.0f;
            int whole = (int)scaled;
            /* Tiny integer-to-string conversion to keep libc dependencies low. */
            char digits[16];
            int digit_count = 0;
            if (whole < 0) {
                whole = 0;
            }
            do {
                digits[digit_count++] = (char)('0' + (whole % 10));
                whole /= 10;
            } while (whole > 0 && digit_count < (int)sizeof(digits));
            while (digit_count > 0 && length < (int)sizeof(text) - 1) {
                text[length++] = digits[--digit_count];
            }
            if (length < (int)sizeof(text) - 1) {
                text[length++] = '%';
            }
            text[length] = '\0';
            set_string((char*)ptr, 64, text);
        }
        return 0;

    default:
        return 0;
    }
}

static void mock_set_parameter(AEffect* effect, int32_t index, float value) {
    MockPlugin* plugin = (MockPlugin*)effect->object;
    if (index == 0) {
        plugin->gain = value;
    }
}

static float mock_get_parameter(AEffect* effect, int32_t index) {
    MockPlugin* plugin = (MockPlugin*)effect->object;
    if (index == 0) {
        return plugin->gain;
    }
    return 0.0f;
}

static AEffect* create_plugin(AudioMasterCallback callback) {
    MockPlugin* plugin = (MockPlugin*)calloc(1, sizeof(MockPlugin));
    if (plugin == NULL) {
        return NULL;
    }

    plugin->callback = callback;
    plugin->gain = 1.0f;
    plugin->sample_rate = 44100.0f;
    plugin->block_size = 1024;
    plugin->editor_rect.top = 0;
    plugin->editor_rect.left = 0;
    plugin->editor_rect.bottom = 220;
    plugin->editor_rect.right = 320;
    set_string(plugin->name, sizeof(plugin->name), "Klyntone Mock");

    plugin->effect.magic = EFFECT_MAGIC;
    plugin->effect.dispatcher = mock_dispatcher;
    plugin->effect.process = mock_process;
    plugin->effect.setParameter = mock_set_parameter;
    plugin->effect.getParameter = mock_get_parameter;
    plugin->effect.numPrograms = 1;
    plugin->effect.numParams = 1;
#ifdef MOCK_INSTRUMENT
    plugin->effect.numInputs = 0;
#else
    plugin->effect.numInputs = 2;
#endif
    plugin->effect.numOutputs = 2;
    plugin->effect.flags = EFFECT_FLAG_HAS_EDITOR | EFFECT_FLAG_PROGRAM_CHUNKS;
#ifndef MOCK_NO_REPLACING
    plugin->effect.flags |= EFFECT_FLAG_CAN_REPLACING;
    plugin->effect.processReplacing = mock_process_replacing;
#endif
#ifdef MOCK_INSTRUMENT
    plugin->effect.flags |= EFFECT_FLAG_IS_SYNTH;
#endif
    plugin->effect.initialDelay = 0;
    plugin->effect.object = plugin;
    plugin->effect.uniqueID = 0x4b4d4f4b; /* 'KMOK' */
    plugin->effect.version = 1;

    return &plugin->effect;
}

#if !defined(MOCK_NO_ENTRY) && !defined(MOCK_ONLY_MAIN)
AEffect* VSTPluginMain(AudioMasterCallback callback) {
    return create_plugin(callback);
}
#endif

#if !defined(MOCK_NO_ENTRY)
AEffect* main(AudioMasterCallback callback) {
    return create_plugin(callback);
}
#endif
