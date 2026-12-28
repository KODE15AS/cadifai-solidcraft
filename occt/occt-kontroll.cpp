// occt-kontroll: leser en STEP-fil med OpenCascade (OCCT) og kontrollerer
// geometrien. Brukes av tjeneren før en eksport merkes produksjonsklar
// (beslutning 12 i handoveren).
//
// Bruk:  occt-kontroll <fil.step>
//
// Svaret er én linje JSON på stdout, alltid med avslutningskode 0 når
// programmet kom så langt at det kunne svare:
//
//   lest         fila ble lest og ga en form
//   gyldig       BRepCheck_Analyzer fant ingen feil i formen
//   solider      antall legemer
//   skall        antall skall, og hvor mange av dem som ikke er lukket
//   lose_flater  flater som ikke hører til noe skall
//   volum_mm3, areal_mm2, min, maks
//
// Dommen (produksjonsklar eller ikke) felles av tjeneren, som holder
// tallene opp mot det SolidCraft selv målte (tjener/src/cad.rs).

#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <IFSelect_ReturnStatus.hxx>
#include <Message.hxx>
#include <Message_Messenger.hxx>
#include <Message_PrinterOStream.hxx>
#include <STEPControl_Reader.hxx>
#include <Standard_Failure.hxx>
#include <Standard_Version.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopoDS_Shape.hxx>

#include <cmath>
#include <cstdio>
#include <string>

static std::string tekst(const std::string& s) {
  std::string ut = "\"";
  for (unsigned char c : s) {
    if (c == '"' || c == '\\') {
      ut += '\\';
      ut += static_cast<char>(c);
    } else if (c < 0x20) {
      ut += ' ';
    } else {
      ut += static_cast<char>(c);
    }
  }
  return ut + "\"";
}

static int feil(const std::string& hva) {
  std::printf("{\"lest\":false,\"feil\":%s}\n", tekst(hva).c_str());
  return 0;
}

static std::string tall(double v) {
  if (!std::isfinite(v)) return "null";
  char buf[64];
  std::snprintf(buf, sizeof buf, "%.6f", v);
  return buf;
}

static int antall(const TopoDS_Shape& form, TopAbs_ShapeEnum slag) {
  TopTools_IndexedMapOfShape kart;
  TopExp::MapShapes(form, slag, kart);
  return kart.Extent();
}

int main(int argc, char** argv) {
  if (argc != 2) {
    std::fprintf(stderr, "bruk: occt-kontroll <fil.step>\n");
    return 2;
  }
  // OCCT skriver ellers statistikk til stdout, midt i svaret.
  Message::DefaultMessenger()->RemovePrinters(STANDARD_TYPE(Message_PrinterOStream));

  try {
    STEPControl_Reader leser;
    if (leser.ReadFile(argv[1]) != IFSelect_RetDone) return feil("STEP-fila kunne ikke leses");
    if (leser.TransferRoots() < 1) return feil("STEP-fila har ingen former som kan overføres");
    TopoDS_Shape form = leser.OneShape();
    if (form.IsNull()) return feil("STEP-fila ga ingen form");

    BRepCheck_Analyzer analyse(form, Standard_True);
    const bool gyldig = analyse.IsValid();

    TopTools_IndexedMapOfShape skall;
    TopExp::MapShapes(form, TopAbs_SHELL, skall);
    int aapne = 0;
    for (int i = 1; i <= skall.Extent(); ++i) {
      if (!BRep_Tool::IsClosed(skall(i))) ++aapne;
    }
    int lose = 0;
    for (TopExp_Explorer e(form, TopAbs_FACE, TopAbs_SHELL); e.More(); e.Next()) ++lose;

    GProp_GProps volum, areal;
    BRepGProp::VolumeProperties(form, volum);
    BRepGProp::SurfaceProperties(form, areal);

    Bnd_Box boks;
    BRepBndLib::AddOptimal(form, boks, Standard_False, Standard_False);
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    if (!boks.IsVoid()) boks.Get(x0, y0, z0, x1, y1, z1);

    std::printf(
        "{\"lest\":true,\"gyldig\":%s,\"solider\":%d,\"skall\":%d,\"aapne_skall\":%d,\"lose_flater\":%d,"
        "\"flater\":%d,\"kanter\":%d,\"hjorner\":%d,\"volum_mm3\":%s,\"areal_mm2\":%s,"
        "\"min\":[%s,%s,%s],\"maks\":[%s,%s,%s],\"occt\":%s}\n",
        gyldig ? "true" : "false", antall(form, TopAbs_SOLID), skall.Extent(), aapne, lose,
        antall(form, TopAbs_FACE), antall(form, TopAbs_EDGE), antall(form, TopAbs_VERTEX),
        tall(volum.Mass()).c_str(), tall(areal.Mass()).c_str(),
        tall(x0).c_str(), tall(y0).c_str(), tall(z0).c_str(), tall(x1).c_str(), tall(y1).c_str(), tall(z1).c_str(),
        tekst(OCC_VERSION_COMPLETE).c_str());
    return 0;
  } catch (const Standard_Failure& e) {
    return feil(std::string("OpenCascade feilet: ") + (e.GetMessageString() ? e.GetMessageString() : "ukjent feil"));
  } catch (...) {
    return feil("OpenCascade feilet");
  }
}
