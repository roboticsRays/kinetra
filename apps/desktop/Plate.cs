using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;
using System.Web.Script.Serialization;
using System.Windows.Media.Media3D;

class Plate {
    public double[] Size;
    public double Volume;
    public byte[][] Files;
    public MeshGeometry3D Mesh;
    public static readonly string[] Extensions={"step","stl","sc"};

    public static Plate Build(double[] p) {
        double w=p[0],h=p[1],t=p[2],d=p[3],a=p[4];
        if(p.Any(x=>!(x>=0.1 && x<=2000))) throw new Exception("Допустимый диапазон от 0,1 до 2000 мм.");
        if(w<=2*a+d || h<=d || a<=d/2) throw new Exception("Отверстия пересекаются или выходят за границу детали.");
        var json=new JavaScriptSerializer();
        var script=new {commands=new object[]{
            new {command="sketch.create", @params=new {plane="XY",name="Plate"}},
            new {command="sketch.line", @params=new {points=new double[][]{new double[]{0,0},new[]{w,0},new[]{w,h},new[]{0,h}},closed=true}},
            new {command="sketch.circle.center", @params=new {center=new[]{a,h/2},diameter=d}},
            new {command="sketch.circle.center", @params=new {center=new[]{w-a,h/2},diameter=d}},
            new {command="sketch.finish", @params=new {}},
            new {command="solid.extrude", @params=new {distance=t,body_name="Panel"}}
        }};
        string dir=Path.Combine(Path.GetTempPath(),"SolidarCAD-"+Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(dir);
        try {
            File.WriteAllText(Path.Combine(dir,"input.json"),json.Serialize(script),new UTF8Encoding(false));
            var exe=Environment.GetEnvironmentVariable("SOLIDCRAFT_CLI") ??
                Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),"SolidCraft","solidcraft-cli.exe");
            if(!Path.IsPathRooted(exe)||!File.Exists(exe)) throw new Exception("Укажите полный путь к solidcraft-cli.exe в SOLIDCRAFT_CLI.");
            var psi=new ProcessStartInfo(exe,"run input.json --param-check strict --out panel.step --out panel.stl --save panel.sc"){
                WorkingDirectory=dir,CreateNoWindow=true,UseShellExecute=false,RedirectStandardOutput=true,RedirectStandardError=true
            };
            using(var proc=Process.Start(psi)){
                var report=proc.StandardOutput.ReadToEndAsync();
                var error=proc.StandardError.ReadToEndAsync();
                if(!proc.WaitForExit(30000)){proc.Kill();proc.WaitForExit();throw new Exception("Превышено время построения.");}
                if(proc.ExitCode!=0) throw new Exception("Ошибка построения. "+error.Result);
                dynamic obj=json.DeserializeObject(report.Result);
                dynamic body=obj["bodies"][0];
                double volume=Convert.ToDouble(body["volume_mm3"]);
                if(obj["bodies"].Length!=1 || !body["closed"] || body["face_types"]["cylinder"]!=2 ||
                   !(Math.Abs(volume-(w*h-Math.PI*d*d/2)*t)<=0.001)) throw new Exception("Ошибка проверки геометрии.");
                var files=Extensions.Select(ext=>File.ReadAllBytes(Path.Combine(dir,"panel."+ext))).ToArray();
                var mesh=new MeshGeometry3D();
                using(var reader=new BinaryReader(new MemoryStream(files[1]))){
                    reader.BaseStream.Position=80;
                    uint count=reader.ReadUInt32();
                    if(count==0 || 84L+50L*count!=files[1].Length) throw new Exception("Повреждена сетка STL.");
                    for(int i=0;i<count;i++){
                        reader.BaseStream.Position+=12;
                        for(int j=0;j<3;j++){
                            mesh.TriangleIndices.Add(mesh.Positions.Count);
                            mesh.Positions.Add(new Point3D(reader.ReadSingle()-w/2,reader.ReadSingle()-h/2,reader.ReadSingle()-t/2));
                        }
                        reader.ReadUInt16();
                    }
                }
                mesh.Freeze();
                return new Plate{Mesh=mesh,Volume=volume,Size=p,Files=files};
            }
        }finally{Directory.Delete(dir,true);}
    }
}
