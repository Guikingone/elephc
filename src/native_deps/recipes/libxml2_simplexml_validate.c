/* Purpose: DTD, XML Schema and RELAX NG validation for the DOM bridge.
 * Called from: elephc-xml; appended to the managed libxml2 shim, after libxml2_simplexml.c,
 * whose per-operation diagnostic capture it reuses.
 * Key details: libxml2 reports validation errors to its thread's structured handler, as it does
 * under PHP; the previous handler is restored before returning, so nothing outlives the call.
 */
#include <libxml/valid.h>
#include <libxml/xmlschemas.h>
#include <libxml/relaxng.h>

/* Schema and DTD messages are printed bare; the parser's and the loader's keep their position. */
static void sx_validation_error(void *raw, const xmlError *error) {
    struct sx_diagnostics *capture = raw;
    if (!error) return;
    /* php names an unreadable resource without the reason libxml2 2.14 and later append. */
    static const char prefix[] = "failed to load \"";
    const char *message = error->message ? error->message : "";
    const char *reason = strstr(message, "\": ");
    if (error->domain == XML_FROM_IO && reason && !strncmp(message, prefix, sizeof(prefix) - 1)) {
        const char *name = message + sizeof(prefix) - 1;
        size_t size = strlen(message) + sizeof("external entity ");
        char *text = xmlMalloc(size);
        if (!text) return;
        snprintf(text, size, "failed to load external entity \"%.*s\"\n", (int)(reason - name), name);
        xmlError plain = *error;
        plain.code = XML_IO_LOAD_ERROR;
        plain.message = text;
        capture->formatted = 1;
        sx_diagnostic_error(capture, &plain);
        xmlFree(text);
        return;
    }
    switch (error->domain) {
        case XML_FROM_VALID: case XML_FROM_SCHEMASP: case XML_FROM_SCHEMASV:
        case XML_FROM_RELAXNGP: case XML_FROM_RELAXNGV:
            capture->formatted = 0;
            break;
        default:
            capture->formatted = 1;
    }
    sx_diagnostic_error(capture, error);
}
/* Elements built by a program have no source line; forget the ones re-reading its XML gave them. */
static void sx_forget_lines(xmlNodePtr node) {
    for (; node; node = node->next) {
        if (node->type != XML_ELEMENT_NODE) continue;
        node->line = 0;
        sx_forget_lines(node->children);
    }
}
/* Answers 1 for a valid document, 0 for an invalid one, -1 for a schema that cannot be used. */
static int sx_validate_schema(xmlDocPtr doc, const char *source, int length, int options) {
    xmlSchemaParserCtxtPtr parser = length < 0 ? xmlSchemaNewParserCtxt(source)
        : xmlSchemaNewMemParserCtxt(source, length);
    xmlSchemaPtr schema = parser ? xmlSchemaParse(parser) : NULL;
    if (parser) xmlSchemaFreeParserCtxt(parser);
    if (!schema) return -1;
    xmlSchemaValidCtxtPtr context = xmlSchemaNewValidCtxt(schema);
    int result = -1;
    if (context) {
        xmlSchemaSetValidOptions(context, options & XML_SCHEMA_VAL_VC_I_CREATE);
        result = xmlSchemaValidateDoc(context, doc) == 0;
        xmlSchemaFreeValidCtxt(context);
    }
    xmlSchemaFree(schema);
    return result;
}
/* The RELAX NG counterpart of sx_validate_schema. */
static int sx_validate_relaxng(xmlDocPtr doc, const char *source, int length) {
    xmlRelaxNGParserCtxtPtr parser = length < 0 ? xmlRelaxNGNewParserCtxt(source)
        : xmlRelaxNGNewMemParserCtxt(source, length);
    xmlRelaxNGPtr schema = parser ? xmlRelaxNGParse(parser) : NULL;
    if (parser) xmlRelaxNGFreeParserCtxt(parser);
    if (!schema) return -1;
    xmlRelaxNGValidCtxtPtr context = xmlRelaxNGNewValidCtxt(schema);
    int result = -1;
    if (context) {
        result = xmlRelaxNGValidateDoc(context, doc) == 0;
        xmlRelaxNGFreeValidCtxt(context);
    }
    xmlRelaxNGFree(schema);
    return result;
}
/* Validate `raw`, or without one the document `xml` describes, against its DTD (kind 0), an XML
 * Schema (1) or a RELAX NG grammar (2). A negative `length` makes `source` a file name. */
int elephc_libxml2_v1_sx_validate(void *raw, const char *xml, int xml_length, int kind,
        const char *source, int length, int options, char **diagnostics) {
    diagnostics[0] = diagnostics[1] = NULL;
    xmlDocPtr doc = raw, own = NULL;
    if (!doc) {
        own = xmlReadMemory(xml, xml_length, NULL, NULL,
            XML_PARSE_NOERROR | XML_PARSE_NOWARNING | XML_PARSE_HUGE);
        /* A document nothing was added to serializes to a declaration, which does not parse. */
        if (!own) own = xmlNewDoc(BAD_CAST "1.0");
        if (!own) return -1;
        sx_forget_lines(own->children);
        doc = own;
    }
    struct sx_diagnostics capture = { xmlBufferCreate(), 0, 0, NULL, xmlBufferCreate() };
    xmlStructuredErrorFunc handler = xmlStructuredError;
    void *context = xmlStructuredErrorContext;
    xmlSetStructuredErrorFunc(&capture, sx_validation_error);
    int result = -1;
    if (kind == 1) result = sx_validate_schema(doc, source, length, options);
    else if (kind == 2) result = sx_validate_relaxng(doc, source, length);
    else {
        xmlValidCtxtPtr valid = xmlNewValidCtxt();
        if (valid) {
            result = xmlValidateDocument(valid, doc) != 0;
            xmlFreeValidCtxt(valid);
        }
    }
    xmlSetStructuredErrorFunc(context, handler);
    sx_diagnostic_finish(&capture, diagnostics);
    if (own) xmlFreeDoc(own);
    return result;
}
